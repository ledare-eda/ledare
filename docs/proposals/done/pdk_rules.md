<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: an index of the PDKs' rules, each answered

Status: done. Step 1 built the index, `<pdk>_rules.txtpb`, and its test
(commit b90bf30ab to commit 1c2a367d5): every rule that the PDKs' sources say isn't checked, and
every guideline, recommendation and criterion that they give, answered by
its ID in the user's four parts where it applies to a block, or with why
it is the chip's or doesn't apply. The later steps that the inventory
showed are built, G30 the last (commit 02f831ad3), and so are checks for the last
answers that lacked one: SH.6's shallow U's, 14.3.4 items 3 and 4,
SKY130's poly.4 at a gate's end cap and GF180MCU's NDMY notches (commit 531859e44,
Commit 7facbc6b5). The completion criterion below is met: every hard rule and
recommendation is encoded, except where it can't be or doesn't make sense,
and each such answer says why. Of the 105 rows answered in four parts, 48
parts are "not possible", each with why: 45 outcomes, 2 techniques and 1
check, of which 2 are by decision, rcx.rst's outcome and hvnwell's note's
technique. 92 entries are answered unchecked, 6 of sky130A's and 86 of
gf180mcuD's. 19 of them say why no check holds them: an unpublished
source, the processed wafer, a procedure of the foundry's or the
designer's, a shape that Ledare can't draw, nothing asked of a block's
layout, or, for 5.3 item 6's run length, a decision. The other 73 say what
holds them: 69 the PDK's fill scripts, which draw each block's own fill,
62 of them on the fill's pattern, its spaces from what a block draws and
the areas that it states, which fill_pattern_test holds on fixtures of
Ledare's own. No step and no entry waits: every step of rules_steps.txtpb
is built, and neither index has an entry with `later_steps`, `not_yet` or
an answer containing "Not yet".

| PDK | Waiting entries | Named steps: entries |
|---|---:|---|
| sky130A | 0 | none |
| gf180mcuD | 0 | none |

[Later steps](#later-steps) lists the steps; decisions/ records each
decision with its MR.

The user's completion criterion (2026-11-04) is:

> In my view the work we're doing now is not complete until all of the
> hard PDK rules and all of the PDK recommendations are encoded, except
> in cases we really can't or it doesn't make sense

We read this as the condition for moving the proposal to
`proposals/done/`: every rule left out must answer why it cannot be
done or does not make sense.

The user, on 2026-10-31, having read commit 5e67809eb's list "GF180MCU guidelines
still not held after this change":

> It's a bit surprising to me that all of these are missing. I feel
> that with signoff.md I asked to add all relevant PDK checks, and then
> I asked the same thing again in what resulted in estimates.md, and now
> I have another pretty long list of things.
>
> Does this need to become yet another proposal? Just like the ones
> before it I think we need, whenever it makes sense, to be able to
> specify intent, to be able to specify the technique, to be able to
> check that the technique was implemented, and to be able to measure
> the outcome in simulations (not all of these will be possible for all
> the things)

The coordinator recommended a proposal of another kind, organised by the
PDKs' rules rather than by Ledare's hazards, and the user asked for it.

## Summary

[signoff.md](signoff.md) and [estimates.md](estimates.md) each
start from what Ledare knows to check, a catalogue of hazards and the gaps
in the PDKs' answers to it, and so neither can show a rule of a PDK that
no hazard took. This proposal starts from the other end: **an index of
every rule that a PDK's sources say isn't checked, and of every guideline,
recommendation and criterion that they give, by the PDK's rule ID, read
from its manual**, each answered in the user's four parts, which are
concepts.md's four things that a technique needs, read by rule
([Its answer](#its-answer)):

- **intent**: a way for a block to say that it wants what the rule asks,
  or none needed, where the rule holds every block alike;
- **technique**: a way to draw it;
- **check**: a check that the drawn cell does it;
- **outcome**: a simulation that measures what it buys, or, named so,
  an analytical estimate of it ([Its answer](#its-answer)).

Each part points to what provides it today, says that it isn't possible
and why, or says that it isn't built yet and names the step that would
build it. A row can instead be the chip's, or not apply, because the
descriptor has no such device or layer, each with the reason. A test
fails on a rule ID that a PDK's manual or deck flags and the index
doesn't answer, so that a new PDK or a newly flagged rule can't drop out
silently, and on a line of the manuals that names a guideline, a
recommendation, "avoid" or "should" and that the index hasn't answered,
so that a guideline in prose that an update adds is read
([The test](#the-test)).

Reading the manuals for the [inventory](#the-inventory), rather than
Ledare's lists, found:

- **GF180MCU's section 5, "DFM Guidelines"**: 36 guidelines (SH.1 to
  SH.9, DMF.1 to DFM.11, 5.3's ten and 5.4's five, "Essential
  Guidelines for Analog Design"). drm_16 doesn't list them, and no
  Ledare document names one. 5.4's third, "Do not allow any unrelated
  metal/poly2/salicided diffusion routing above or below the precision
  matching components (resistors, capacitors and transistors)", restates
  what MP.10 asks of matched pairs, which 10.6.1 lists as transistors,
  BJTs, capacitors and resistors alike; the matching test holds metal
  over each kind (G5), and not poly, diffusion or what lies under (G4).
- **Of drm_16's 54 rows, 17 that no Ledare document names**, by ID or
  by a family that it names (DCF.\*, CUP.\*, ...). 13 of them don't
  apply: no such layer or device in the descriptor, or a permission.
  Four apply: PL.3b, LU.8, DE.1 and MIMTM.12.
- **The three salicide-block rows of drm_16 don't apply.** O.SB.13,
  O.SB.5b_MV and O.SB.15b are rules of 10.10, "OTP_MK Mark Layer", for
  one-time-programmable cells, whose allowed minimum is 0, "so DRC deck
  will not check those rules" (drm_10_10.rst). gf180mcuD's descriptor
  has no OTP_MK. The salicide block that its resistors draw is held to
  7.10's SB.1 to SB.16, which the deck codes (`sab.rb`). drm_16's row
  "O.SB.13" carries the text of 10.10's O.SB.12; 10.10's O.SB.13, an
  area, is coded (`otp_mk.rb`, O.SB.13_LV and O.SB.13_MV).
- **drm_16's section numbers aren't today's.** Its "11.0 SCRIBE LINE &
  GUARD RING GUIDELINES" is today's 12.0, its "13.0 RELIABILITY
  GUIDELINES" today's 14.0, and its "14.7.3.6" today's MSLOT.6 (14.6.3);
  by commit 6b18cb974, the first two come from an edition before
  revision 7, and the third from a later one.
- **The pinned KLayout deck marks 29 rules "is not a DRC check"** in its
  comments (`poly2.rb`: "Rule PL.3b_LV is not a DRC check"; `dualgate.rb`:
  "rule DV.4 is not a DRC check"), and CO.6iii "CO.6c guideline
  (intentionally not implemented)" (`contact.rb`). 13 of the 29 aren't
  in drm_16: NW.6_MV, PL.12_LV, O.PL.5a, O.PL.5b, O.SB.5a, O.SB.12,
  MDN.10, MDN.13, MDN.16, MDP.13, MDP.14, Y.DF.4d and Y.PL.6. None
  applies, and the deck codes NW.6 and PL.12 themselves. drm_16 in turn
  lists what the deck has no comment for: LU.7 to LU.10, Vn.3iii,
  Vn.4iii, G.MIM and the matched-pair guidelines among them. So the test
  reads both.
- **LU.1 to LU.5 are in no deck and not in drm_16.** signoff.md knew it:
  the tap distance holds LU.3 and LU.4, and LU.1, LU.2 and LU.5 don't
  apply.
- **The deck doesn't code DCF.8b and DCF.11b**, which the manual marks
  "For DRC", and no comment says so: a row of dummy COMP or a substrate
  tie between a RES_MK or an NDMY mark and a transistor's channel, where
  the mark exceeds 80 µm both ways. A block's resistors draw RES_MK and
  its MIMs NDMY. The other rules that the deck doesn't code, unmarked,
  are the chip's or of devices that the descriptor doesn't have
  ([A row](#a-row)).
- **GF180MCU's 14.3 asks that a diffusion that a circuit "expects ... to
  be forward biased under any circuit operation situations" be marked by
  Latchup_MK and "follow the I/O latchup rules"**, a block's diffusion
  as much as a pad's. signoff.md notes it under "What is the chip's",
  with IO.0, as what Ledare can't draw; the index gives it a row of its
  own, and steps G6 and G7.
- **SKY130's criteria page, "Criteria & Assumptions"
  (assumptions.rst)**, which no list of Ledare's read: "Minimum mcon
  overlap onto LI for reproducible contact resistance", 0.12 µm
  (TCONOVLP), SKY130's counterpart of CO.6iii, which sky130A layouts drew
  at 0 until G22, against the premise of the `matched_cuts` answer then
  ([SKY130](#sky130)); a poly resistor's width and spacing "to reduce CD
  variation", 0.33 and 0.48 µm, where sky130A's resistors drew strips
  0.21 µm apart until G23; and a MIM's aspect ratio, 20.
- **SKY130's parasitic extraction page**: "Routing and placement of
  devices over or under Precision resistors (xhrpoly_X_X) should be
  avoided" (rcx.rst), of every res_high_po, which no list of Ledare's
  has; the same page says that their coupling "is not included in
  layout RCX", and Magic's extraction leaves it out too.

The inventory has 241 rows: 175 of GF180MCU and 66 of SKY130. Of them,
105 apply to a block and are answered in four parts, 3 are sections
answered by their rules' rows, 68 don't apply, 56 are the chip's, and 9,
the dummy fill's pattern, are held by each block's own fill (G30). Of
the 105, 104 have a check today, in full or in part, 14.1.4.1 b on hot
carriers among them, of the devices that a block states (G21;
[Decisions](#decisions), 8), DFM.7 and DFM.8 among them, whose rows draw
G13's figures, and none waits for a later step. 1 can't have one: the
duty cycle of a gate's excursions, which Ledare holds at the DC maximum,
the strictest reading. The bus's pictured square turns have a package
check ([What the inventory comes to](#what-the-inventory-comes-to)).

What it proposes, which the user decided by taking each recommendation
([Decisions](#decisions)):

- **A guideline that gives no figure is a gap, not "not possible".** A
  figure with a basis fills it. An estimate fills a missing PDK figure;
  where a PDK's other rule supplies a figure that drawing can read,
  G13 uses Ledare's reading of it in a default-on technique with a
  stated opt-out and an independent check. Each result names its basis
  ([Where a PDK gives no figure](#where-a-pdk-gives-no-figure)).
- **The index in a file of its own per PDK**, `<pdk>_rules.txtpb`, as it
  is another kind of thing than the sign-off file: the PDK's rules by
  their IDs, answered across all four parts, where the sign-off file
  answers Ledare's hazards. Reruns don't decide it: in the sign-off
  file, with a build step that extracts each reader's part, as the user
  suggested, an edit of a row would rerun little more
  ([Decisions](#decisions), 1).
- **The test reads the manuals themselves**, pinned as Bazel
  repositories, GF180MCU's at the commit that the pinned PDK names; the
  deck's comments; and a stored list of the lines that a sweep of the
  manuals matches, each answered once. So the IDs that a manual flags,
  and the guidelines in its prose, are found without a list of IDs that
  the index's author typed.
- **Step 1 builds the index and its test alone**, every row as this
  proposal answers it, and changes no check, no drawing and no figure.
- **Later steps were the gaps**, listed with the rows that each answers;
  the user chose them, and each is built.
- **Decisions revisited, as calls, each with its cost unmeasured, and
  each decided as recommended:** signoff.md's decision 15 holds
  CO.6iii, Vn.3iii and Vn.4iii on matched devices alone, where a block
  could ask for the same figure on other nets, which G9 took up as one
  later step, decision 15 kept until then ([Decisions](#decisions), 4);
  estimates.md counts gf180mcuD's contact coverage no gap, which G20
  fills (7), leaves hot carriers unchecked, which G21 checks against
  rough figures of Ledare's (8), and leaves without an estimate what it
  found nothing to base one on, which stays so (9); and sky130A's
  `matched_cuts` answer rests on a premise that the criteria page
  contradicts, which G22 corrects with the answer (10).

## Why the lists kept surfacing

The coordinator's diagnosis, checked against the repository and the
manuals on 2026-10-31:

- **signoff.md's completeness test runs one way. Confirmed.**
  `DescriptorTest.test_every_hazard_is_answered`
  (ledare/layout/tech_test.py) fails a PDK that leaves a hazard of
  `Signoff` unanswered, finding the hazards by reflection
  (`catalogue.unanswered`). Nothing reads a PDK's list of rules, so a
  rule that maps to no hazard fails nothing. signoff.md cites drm_16's
  54 entries in its Summary and answers those that its hazards took. Of
  the 54, these IDs appear in no Ledare document, nor under a family
  that one names: DN.Note1, LPW.4, NW.7, DF.1b, DF.15a, DF.15b, DV.4,
  PL.3b, Vn.5, MIM.12, MIMTM.12, O.SB.13, O.SB.5b_MV, O.SB.15b, LU.8,
  14.7.3.6 and DE.1 (a grep of signoff.md, estimates.md, decisions/ and
  the PDK files). PL.10 has one line, as uncoded (signoff.md, "Resistor
  current density").
- **estimates.md inherited the same blind spots. Confirmed.** Its
  inventory is "from the PDKs' sign-off files and descriptors (every
  hazard and figure that they answer unchecked), layout_coverage.md's
  model gaps and proposals/done/matching.md's 'Not yet at all'"
  (estimates.md, "The inventory"). Its question is a figure that a PDK
  doesn't publish; a guideline that states its figure, as PL.3b's
  0.26 µm, isn't one.
- **The user's decisions scoped some rules down. Confirmed**, and both
  stand here:
  - CO.6iii, Vn.3iii and Vn.4iii are held on matched devices' cuts
    alone (signoff.md, decision 15, after 8b's probe found 12,422 of
    gf180mcuD's 12,758 contacts short); commit 5e67809eb extended Vn.3iii and
    Vn.4iii to every via1 on the Metal1 that joins a matched device's
    contacts;
  - Via2 to Via4 are held to none of them (commit 5e67809eb: "Via2 to Via4 have
    none").
- **commit 5e67809eb's list was selected by judgment from drm_16 and the catalogue,
  and is incomplete. Confirmed.** commit 5e67809eb drew it "From
  proposals/done/signoff.md's catalogue and the design manual's 'Rules
  not coded' (drm_16) and its guidelines, those that a block can break".
  It leaves out section 5's 36 guidelines, 14.3's forward-biased
  diffusions, DE.1, MIMTM.12 and 7.7's note 2 on dummy poly, and names
  14.1.4.1's five guidelines on hot carriers only as aging, "no figure
  to hold". Its reading of DF.1b, the LVPWELL resistor note, PRES.8 and
  LRES.8 as for classes that the descriptor doesn't have is right.
- **The three salicide-block rules: answered.** They are 10.10's OTP
  rules and don't apply ([above](#summary)).

Underneath all of these: each list so far was built from what Ledare
checks, and a rule that nothing in Ledare names has no way in. SKY130's
criteria page, which no list read, is the same blind spot on the other
PDK.

## The design

### A row

A row is one rule of a PDK that its sources say isn't checked, or one
guideline, recommendation or criterion that they give, by its ID in the
PDK's source:

- **GF180MCU**: every row of drm_16's table, "Rules not coded"
  (tables_clear/70_not_coded_rules_187.csv, 54 rows); the guidelines,
  notes and recommendations elsewhere in the design manual: section 5,
  the notes on the rule pages (7.7's note 2, 7.12's note 2, 7.14's note
  3, 8.0's remedies), 10.6's matched-pair guidelines and notes, and
  section 14's reliability rules and guidelines, which include LU.1 to
  LU.5, in no deck either; and every rule that a comment of the pinned
  KLayout deck, the one that DRC runs, says isn't checked.
- **SKY130**: every rule of SkyWater's periphery rules flagged NC ("Rule
  not checked by DRC. It should be used as a guideline only.") or A
  ("Rule documents a functionality implemented in CL algorithms and may
  not be checked by DRC."); every recommendation, flagged RC
  ("Recommended rule at the chip level, required rule at the IP level.")
  or RR ("Recommended rule at any IP level"), which SkyWater's own deck
  checks but for m1.pd.1 to m4.pd.1 (errors.csv) and the open decks may
  not; the rules whose text says that they aren't checked, or that
  another run checks them (hv.X.3, "existence of reverse-bias is not
  checked by the CAD flow"; hvnwell.11, "The rule will be checked in the
  latchup run"); the hvnwell note; the device details' ranges and
  preferences; the criteria page's criteria that say what a layout
  should do and why (TCONOVLP, "for reproducible contact resistance");
  the parasitic extraction page's guideline; and known_issues' "Latchup
  and soft design rules".

Neither PDK publishes a complete list of what its open decks don't code.
This reading met rules that the pinned GF180MCU deck doesn't code, with
no comment that says so: DCF.8b and DCF.11b, which apply, as a block
draws RES_MK and NDMY, and which step 1 gives rows; and PAD.\*, TM.\*,
PM.\*, GR.5, GR.7, GR.8, DCF.1c, DCF.13, DPF.15, DPF.17, DPF.18, DM.1,
DM.2c, the Schottky diode's SK.\* (10.14) and NEO_EE_MK's EE.\* (10.15),
with DM.4 to DM.7, DPF.12 and DPF.13 commented out of the code, each of
them the chip's or of a device or a mark that the descriptor doesn't
have, which their sections' rows answer. A comparison of every rule of
both manuals with the open decks' code is
[Decisions](#decisions), 3's alternative, not step 1.

A source that numbers no rule is cited by its section and item, "5.4
item 3", "7.12 note 2", "14.1.4.1 c", or by its variable's name, as the
criteria page's are (TCONOVLP). A row that names a section, as drm_16's
"10.6.2" and "13.0", is answered by the rows of its rules.

What is no row: a rule that the deck codes (the index isn't DRC's
list); a definition that a coded rule uses (7.12's note 1, 7.14's notes
1 and 2; SKY130's layer tables); a figure of a device that Ledare holds
by its models (the device details' e-test tables); a criterion that is
process data, a mask's least dimension from which a rule derives, or a
figure that a rule holds (XMAXCON's 5.7 µm is licon.12's); and a sample
layout (10.6.3), which the rule that it illustrates answers.

### Its answer

Each part of a row that applies to a block does one of three things:

- **Has**: points to what provides it today, a hazard of the catalogue,
  a check, a rule of the matching test, a construction of the rows or
  the lowering, a statement of intent, a simulation;
- **Not possible**: says why, for one of four reasons: nothing gives a
  basis for a figure or a model ("aging: no lifetime criterion, drift or
  aging model found", estimates.md), a figure would loosen what Ledare
  holds, no choice of a block's moves it ("Ledare draws rectangles
  alone"), or a decision that it names leaves it out (CO.6iii's other
  nets, rcx.rst's outcome). That the PDK gives no figure, or asks for a
  judgement, is never the reason
  ([Where a PDK gives no figure](#where-a-pdk-gives-no-figure));
- **Not yet**: names the step that would build it, one of
  [Later steps](#later-steps), or a step or a proposal of its own that
  another proposal decided (estimates.md's, say).

A part can be split where it differs by what it holds: 5.3 item 6's
check is "Has" for the coupling that the rule is for, which a block's
`Spec.coupling` limits hold, and "No", by decision, for a run's length.

An outcome is a simulation, or, where no simulation measures what the
rule buys, an analytical estimate of it from the quantity that the row's
check measures, named as an estimate and told apart from a simulated
outcome: "Has in part: by Ledare's estimate", which says what the
estimate is and that nothing simulates it. 5.3 item 5's is the only one:
the yield loss that a block's MOS capacitors' gate area, which the check
measures, gives by the Poisson yield, exp(-D0 A), at Ledare's defect
density; the check's figure sets that loss at 1e-5. Nothing computes
that yield; the check reports the area, the figure and their ratio. 5.4
item 4's Monte Carlo, which varies a resistor by Ledare's estimate of
its mismatch, is a simulation, and Has.

The intent part has a fourth answer, **All**: the rule holds every
device or shape of its kind alike (PL.3b, every gate on COMP), or its
condition is one that a check measures (5.3 item 2's "when circuit
density is not limited", as room beside a run; 14.1.4.1 e's
"bi-directional mode", as a current that reverses), so that no block
states anything. A rule that holds what only the block knows needs the
block's statement, which is "Has" where one exists: MP.10's "precision
matching components", the schematic's matched groups at their presets
(intents.md), and 14.1.4.1 c's "speed-critical circuits", G12's nets;
DE.1's "only if necessary" and DFM.9's ring, which later steps gave one
(G16, G6). All is tallied apart from Has, as no statement stands behind
it.

The four parts are concepts.md's four things that a technique needs
before a search can choose it: "A way to state the choice", "A library
rule that draws it", "An independent check that the drawn cell
implements it" and "A reward in the spec's physical model, or schematic
intent that requires it until that model exists" (concepts.md, "Where
layout is going: techniques stated, not drawn"; decisions.md, "Layout
techniques need a statement, drawing rule, independent check and reward
before a search chooses them"; layout_coverage.md, "The four things").
The index reads them by rule, where those read them by technique. So an
outcome that is "not possible" where an intent requires the technique
and a check holds it is what concepts.md allows: the intent stands in
for the reward until a model exists.

A row instead is:

- **the chip's**, with why: what no block's check can settle, as
  signoff.md's "What is the chip's" lists it (pads, the seal ring, ESD,
  I/O latch-up, density, die corners; fill is each block's, G30's);
- **not applying**, with why: the descriptor has no such device or layer
  ("no DNWELL in the descriptor's layout"), or the row asks nothing of
  a layout (a permission, a definition). The test checks that the layers
  and classes that a row names are absent, so that adding one, an `hvi`
  layer to sky130A's descriptor, say, fails the rows that it makes apply
  until they are answered again.

### Where a PDK gives no figure

The user, on 2026-10-31, of estimates.md's principle, "Ledare never
presents a figure that it chose as the PDK's":

> It is ok for Ledare to come up with things that the PDK doesn't
> specify, Ledare just has to make it clear that those things don't come
> from the PDK.
>
> The reasoning here is that Ledare is designed to be used with
> agent-led, and potentially in certain cases more traditional
> algorithmic, circuit optimization, fully closed-loop. This
> optimization is likely to find "cheats" if nothing in Ledare catches
> it. It's better for Ledare to make up some device variation spec for
> resistor values than to take a PDK value of 0, because this would
> incentivize the algorithms to use that type of resistor for all
> accuracy-critical work.

So a part is never "not possible" because the PDK gives no figure. A
guideline that gives none ("better", "slightly bigger", "avoid long"),
or that asks for a judgement ("if there is a space", "when circuit
density is not limited"), is a gap to answer. Whether drawing reads
the figure determines how:

- **An estimate**, in `<pdk>_estimates.txtpb`, with its basis and how
  firm it is, on by default, declined or overridden by a block with a
  reason, and named in every result that rests on it, as gf180mcuD's
  contact coverage is (G20). A check's figure is admitted on any
  basis (estimates.md, "1. What to check"): another rule's figure of the
  same PDK, another PDK's rule or a rule of thumb, each named as firm as
  it is.
- **A layout technique, on by default where room allows, with a stated
  opt-out and an independent check**, where drawing reads the figure.
  G13 reads the PDK's own 5.3 item 2 range of 10 % to 20 %, chooses its
  lower end and rounds to the grid. The lowering draws by that reading
  and the check holds what it draws, as the rows draw and check the tap
  distance. It does not fill a missing PDK figure with an estimate;
  G13's check accepts the drawing made by that default.

The estimates.md proposal rules out drawing from a decline or
override. G13's opt-out is the block's own technique statement, on
which its layout depends, not on a decline or its parent's listing:
estimates.md's and decisions.md's constraints, not a new user decision.
Our reading of the opt-out follows G8's `single_cuts` (verification.md,
"The redundant cuts hold every connection to two cuts ..."): the block
keeps the least where it states so, and the check counts the findings,
Not OK, "Accepts ... (count): <why>", which don't fail the block. A G13
finding that the width pass's outcome explains (no room for its mirror
image, say) is Not OK with that reason; one with neither fails. A DMF.5
finding on a generated landing is Not OK with the blocker recorded at
its cut, and fails where none was recorded, as Ledare's reading and the
deck's differ. A decline remains Not OK with its reason. Sign-off names
the relaxed figure as Ledare's, and DMF.5's end-pad figure as the PDK's.

The user chose the default on 2026-11-04. "Both" means G13's relaxed
drawing and end pads:

> On by default for both sounds like the right choice to me.
> Recommendations in the form of "when circuit density is not limited"
> sound like things Ledare should enforce by default but make it clear
> that it's ok to opt out when appropriate.

Their 2026-11-03 end-pad direction was:

> it seems like it would make sense to make Ledare use the wider pads by
> default, and allow blocks to opt out of them with a "technique". Then,
> these recommended checks could be silenced either with explicit
> opt-out, or perhaps by some kind of intent.

A judgement that only the block can make becomes the block's statement,
which a check of Ledare's holds: which areas are sensitive to fill (G16),
which nets are speed-critical (G12), as a matched group's preset says
which of the matching test's rules it wants.

Each step that brings a figure of Ledare's names its basis, or measures
one first where none is at hand, and says where its report and its line
of the sign-off table call the figure Ledare's: "against Ledare's
estimate", as estimates.md's "The sign-off table" words it, or "to
tolerances of Ledare's own", as gf180mcuD's `left_out` says of MP.3,
MP.7 and MP.8. A step that finds nothing at all to base a figure on
answers its rows "not possible", with that reason. A part that holds a
figure says whose it is: the PDK's, by its rule; Ledare's estimate, by
its name; Ledare's reading of a PDK's figure, as the MIM's matching on
gf180mcuD; or a tolerance of a check of Ledare's.

What stays "not possible":

- **What nothing gives a basis for**, as estimates.md decided after
  looking for one: aging's drift, "no lifetime criterion, drift or aging
  model found"; well proximity, "Nothing confirmed to base a number on";
  lithography and orientation, the dummies' etch with them, "No
  figure found for these processes" (estimates.md, "1. What to check"
  and "What it leaves out"); and a cut's or a wire's local variation, of
  which the PDKs give global figures alone (estimates.md, decision 10).
  The correction above doesn't reach them:
  it is about a figure that a basis gives and the PDK doesn't publish,
  and estimates.md found no basis for these. A figure of Ledare's with
  no basis at all doesn't stand in for them, as
  [Decisions](#decisions), 9 decided.
- **What would loosen what Ledare holds**: a check of the duty cycle of
  a gate's excursions, which Ledare holds at the DC maximum instead.
- **What no choice of a block's moves**: a technique of a bus's 45°
  corners, as Ledare draws rectangles alone. The package's guideline
  deck checks a bus's square turns.
- **What a decision leaves out**: rcx.rst's outcome, the coupling beside
  a res_high_po body, for which no block's spec shows a need.

An outcome that Ledare doesn't simulate, a yield or a latch-up, is held
by the row's check instead: a search meets the check where simulation
can't show the cost. So a row whose check and outcome are both "not
possible" is open to a search, and the index shows which
([What the inventory comes to](#what-the-inventory-comes-to)).

### Where the answers live

**Decided: a file per PDK of its own,
`ledare/pdk/<pdk>_rules.txtpb`, whose message is in
`ledare/pdk/rules.proto`, and which its test alone reads, as text,
because the index is another kind of thing than a sign-off answer.**
Only a file can be tested for completeness, as the coordinator noted.
Which file is decided by what the index is, as the user said of a
file's structure on 2026-10-31: "if splitting it helps build times but
makes the txtpb file structure less logical, consider keeping the file
structure and then adding a build step that extracts only the part a
later build action needs". By that, either file can be had without
reruns (the extraction form below), so the choice is the structure's:

- **Its key is the PDK's.** A row is a rule by the ID that the PDK's
  manual gives it, from a list that the PDK owns and its update
  changes; the sign-off file answers Ledare's catalogue of hazards,
  found by reflection over `Signoff`, the same on every PDK.
- **Most of what it answers isn't sign-off.** Its rows' parts point to
  statements of intent, techniques of the rows and the lowering, and
  simulations, as much as to checks, and of the inventory's 241 rows,
  the 68 that don't apply, the 56 of the chip's and the 9 that each
  block's own fill holds by construction answer nothing that a check
  holds.
- **It cites both of a PDK's files.** Its rows point to hazards that the
  descriptor answers, the tap distance, the voltages, electromigration,
  and sky130A's `matched_cuts`, as much as to the sign-off file's; in
  the sign-off file it would stand beside half of what it cites.
- **It has its own sources and machinery**: the manuals pinned by
  commit, a parser of each PDK's sources, the sweep's list, and steps
  shared by both PDKs, none of which a sign-off answer has.
- **It would be most of the file**: gf180mcuD's 175 rows against the 13
  hazards that its sign-off file answers, so that a reader of the
  answers would look for them inside the index.

What speaks for the sign-off file is that it already holds statements by
rule: `left_out`'s MP.3, MP.4, MP.6 to MP.8, MP.10 and MP.12, and
`matching`'s MP.9, by the comment on MP.1 to MP.13 that the index takes
over ([below](#beside-the-catalogue-the-estimates-and-layout_coveragemd)).
Those are answers that the sign-off table says on a check's line, read
by the checks; the index's rows are read by its test alone.

As nothing but its test reads the file, an edit of a row reruns that
test alone; a file that one test reads gains nothing from a compile,
which the descriptor and the sign-off file have because many programs
load them (commit 333a32fbf). The later steps, which span both PDKs (G4 holds MP.10 on
gf180mcuD and rcx.rst's guideline on sky130A), are in one file,
`ledare/pdk/rules_steps.txtpb`, which both tests read. A row, as a
sketch:

```
# proto-file: ledare/pdk/rules.proto
# proto-message: ledare.RulesIndex
sources {
  name: "design_manual"
  repository: "google/gf180mcu-pdk"
  commit: "a897aa30369d3bcec87d9d50ce9b01f320f854ef"
}
rules {
  id: "PL.3b"
  source: "design_manual: tables_clear/16_Poly2_42.csv"
  text: "Poly2 Space on COMP for low active sheet resistivity "
        "(guideline)"
  kind: GUIDELINE
  parts {
    intent { all {} }
    technique {
      has {
        what: "the rows' shared regions, 0.52 um, a contact between "
              "each two gates"
        refs { code: "ledare/layout/devices/mos.py" }
      }
    }
    check { not_yet { step: "G1" figure: PDK } }
    outcome {
      not_possible {
        reason: "nothing gives how a region's sheet resistance rises "
                "as the space between its gates shrinks"
      }
    }
  }
}
rules {
  id: "O.SB.13"
  source: "design_manual: tables_clear/70_not_coded_rules_187.csv"
  text: "Min Salicide block overlap with poly2 = 0"
  absent {
    layers { name: "otp_mk" gds_layer: 173 gds_datatype: 5 }
    reason: "10.10's rule for OTP cells, marked by OTP_MK, which the "
            "descriptor's layout doesn't have"
  }
}
```

A part that holds a figure names whose it is: `figure: PDK`,
`LEDARE_ESTIMATE` with the estimate's name, `LEDARE_READING` for
Ledare's reading of a PDK's figure, or `LEDARE_TOLERANCE` for a check's
own, as the matching test's. A `has` names what provides it, with
references that the test resolves: a hazard of `Signoff`, by its
field's name; a check, by its key of `CHECKS` (ledare/listing.bzl),
which the test gets as the sign-off table's program does; a rule of the
matching test, by its name in matching.py; a file, which must exist; a
heading of a document, as layout_coverage.md's technique, which must be
there. A `not_yet` names a step of `rules_steps.txtpb`, or a step or a
proposal of another proposal by its path and anchor, so that a step's
rows can be listed, and a step that lands moves its rows from `not_yet`
to `has` in the same change. An `absent` names each layer by Ledare's
name and by its GDS layer and datatype (OTP_MK is 173/5 in the design
manual's drawn layer table), so that a layer added under another name
still fails the row.

*Alternatives:*

- **A field of the sign-off file, with a build step that extracts each
  reader's part** (the extraction form): `Signoff.rules`, a repeated
  message beside `left_out`, with no `answer`, so that the hazards'
  readers pass it by (hazards.py), as the coordinator first suggested.
  It would keep a PDK's sign-off answers and its rules in one file,
  which the decision weighs against what the index is. The
  sign-off
  file's compile, `binary_proto` (ledare/pdk/binary_proto.bzl),
  would write `<pdk>_signoff.binpb` without `rules`, for the programs
  that read it today, and `<pdk>_rules.binpb` with the rules alone, for
  the index's test: one extraction per PDK, the compile with a second
  output, or an action of its own beside it. An edit of a row would then
  rerun the sign-off file's compile, whose `<pdk>_signoff.binpb` would
  come out byte-identical, so that no reader of it reruns, as an edit of
  a comment reruns nothing beyond the compile today (commit 333a32fbf); the rules'
  output; and the index's test. Without the extraction, the file being
  a dependency of every program that reads a sign-off answer, an edit of
  a row would rerun what an edit of gf180mcuD_signoff.txtpb reran, 149
  actions, every sign-off, matching, resistor current and high-voltage
  wells' report, as commit 333a32fbf measured before it compiled the file. Either
  way the field puts the index's messages in, or imported by,
  signoff.proto, so that a change of them reruns what a change of
  signoff.proto does, 261 actions, 0.29 h by commit 333a32fbf's measure of a new
  message and field there, once in step 1 and again with each later
  change of the messages; a message of the compiler's own that wraps
  `Signoff` and the index would spare that, at the cost of the file's
  top-level message no longer being `Signoff`. It would change the
  reasoning of a decided entry, decisions/pdks_and_tools.md, "A sign-off
  answer is in a file that only its readers load, as a report is, ...",
  from a file that only its readers load to sources structured by what
  they hold, from which a build step extracts each reader's part. The
  user decided the file of its own, so the entry stands.
- **A table in markdown**, this proposal's or layout_coverage.md's, with
  a test that parses it: decisions.md, "Protobuf for Ledare's own data
  formats"; and layout_coverage.md is by technique, where 134 of the
  rows are the chip's or don't apply and have none.
- **One file for both PDKs**: a PDK's rules are its own, and its update
  changes its rows alone, as estimates.md rejected one file of estimates
  for every PDK. The steps alone are shared.

### The test

`//ledare/pdk:<pdk>_rules_test`, a test per PDK of pdks.bzl, which
names a parser of the PDK's sources, fails:

1. **On a rule ID that the PDK's sources flag and the index doesn't
   answer.** The test reads the sources from the pinned repositories
   ([Decisions](#decisions), 2) and parses the tables that flag rules:
   - GF180MCU: drm_16's CSV, every row; the rows of the rule tables that
     carry drm_16's star (`PL.3b*`, `LU.7*`, ...); the rows whose comment
     or ID says Guideline (55_Latch-up_152.csv's LU.7 to LU.10,
     37_Matched_pair_layout_guidelines_97.csv's MP.1 to MP.13, the MIM
     tables' Guideline rows); and every rule that a comment of the
     pinned KLayout deck's rule decks, which the PDK's own Bazel
     repository already holds, says isn't checked, in any case and in
     each of the forms that the deck uses: "Rule PL.3b_LV is not a DRC
     check", "rule DV.4 is not a DRC check", "CO.6c guideline
     (intentionally not implemented)". An ID with the suffix _LV or _MV
     is its rule for 3.3 V or for 5 and 6 V devices: PL.3b_LV and
     PL.3b_MV are PL.3b's row, and NW.6_MV is a row of its own, as the
     deck codes NW.6.
   - SKY130: every rule of periphery-rules.rst, or of the per-section
     CSVs that periphery-split-csv.py writes from periphery.csv, flagged
     NC, RC, RR or A. Not periphery.csv itself (docs/rules/periphery/),
     which puts NC in the value column of nine rules (denmos.9a and 9b,
     depmos.9a and 9b, vhvi.vhv.1 to 4 and 6), where the script moves it
     to their flags. An ID is its section's prefix and its row's suffix
     (`(denmos.-)` and `9a`), and some render with a dash (`li.2.-`,
     `pwres.1.-`, and `m1.-` to `m4.-` for m1.X.1 to m4.X.1), which the
     parser maps to the IDs that the index uses.

   The tables have quirks that no rule of a parser reads, as the review
   of commit 6b18cb974 found them: a star means "Recommended" on some pages ("\*\*"
   on G.HVNESD, G.HVPESD, 7.3's Note.1 and DF.15a and b) and a DRC
   tolerance on others (9.4.3's TM.2\* and TM.3b\*), and sits in a value
   (MT.1's "0.44\*", O.SB.5b's "0\*") or a description ("\*LDMOS", CO.6
   III, Vn.3 iii, Vn.4 iii); GR.9's ID cell reads "R.9 (1)\*"; DN.Note1
   and 7.3's Note.1 are both "Note.1"; G.MIM's and G.MIMTM's ID cells
   read "Guideline"; and the deck's CO.6c is drm_16's CO.6iii. So the
   parser holds a list of exceptions, each a cell as its table gives it
   with the index's ID or "not a flag": a list that the index's author
   types, of the kind rejected below, but of cells, not of rules. Each
   entry names the cell that it reads, so that the test fails where the
   cell no longer reads so.

   A row that names a section answers the IDs that the parser flags in
   the tables that it lists: drm_16's 10.6.2, 11.0 and 13.0, and the
   sections of the chip's (9.0 to 9.4, 12, 13, 14.4 and 14.5), whose
   tables flag PAD.1 to PAD.21 under "GUIDELINE NO.", DM.1 to DM.10
   under "LAYOUT GUIDELINE", CUP.7 f and G.LVESD.\*. A row of an ID's
   own answers it instead.

   And the test fails on a file of a source that no row cites and that
   the index doesn't list as read without rows, with why ("the deck
   codes its rules"), so that a section that an update adds is read:
   GF180MCU's drm_\*.rst and tables; SKY130's rules pages, its criteria
   page and tables, device details and known_issues.rst, whose list is
   [SKY130](#sky130)'s.
2. **On a row whose text isn't in its source.** A row that no table
   flags, 7.12's note 2 or 5.4's item 3, quotes the source's words,
   which the test finds in the named file with whitespace, rst markup
   (roles such as `:drc_tag:`, emphasis, escapes) and the kinds of
   quote marks aside; a "..." in a quote matches any text between its
   parts within one paragraph or table row. A row whose words exist
   only in an image, as SH.9's "Fill whole width of resistor by
   contacts" in images/sh9.png, cites the image and quotes nothing, and
   the test checks that the image is at the pinned commit. So an update
   of the manual that rewords or drops a quote fails, and its row is
   read again.
3. **On a source read at another commit than the pinned one.** Each
   `sources` entry names the commit that the index was read at, which
   must be the pinned repository's. For GF180MCU that is the
   `gf180mcu_pdk` reference of the pinned PDK's `.config/nodeinfo.json`
   (a897aa30 today), so a new PDK release that moves it fails until the
   index's pin is edited too. The edit is no proof that the manual's
   diff was read; check 6 holds the lines that it sweeps. SKY130's
   nodeinfo.json names no commit of google/skywater-pdk, so its pin
   moves only when the index's author moves it, and no update of
   SkyWater's documents fails this check.
4. **On an answer that is incomplete or doesn't resolve**: a row with
   neither four parts nor a whole-row answer; a part without one of its
   answers; a reference that doesn't resolve; a `not_yet` step that
   `rules_steps.txtpb` doesn't list; an `absent` layer or class that the
   descriptor has, by Ledare's name or by its GDS layer and datatype.
5. **On a PDK without an index, or without a parser of its sources.** A
   new PDK writes its index with its descriptor, and a parser of its
   sources, code of its own as they are formatted their own way, which
   must find at least one ID, so that a PDK whose parser reads nothing
   fails rather than passing with an empty index.
6. **On a line that a sweep of the sources matches and the index hasn't
   answered** ([Decisions](#decisions), 2). The test runs the sweep over
   the pinned sources and compares its lines with a stored list,
   `<pdk>_rules_sweep.txtpb`, each line, by its file and its text,
   answered once: by a row's ID, or as no rule, with why ("a heading",
   "a CUP table's Guideline cell"). The sweep, at the commits read here:

   ```
   grep -rinE 'guideline|recommend|avoid|should' \
     --include='*.rst' --include='*.csv' \
     docs/physical_verification/design_manual
   ```

   in google/gf180mcu-pdk at de3240d7, whose design manual is
   a897aa30's, matches 239 lines, 133 of them in its rst files; and

   ```
   grep -rinE 'guideline|recommend|avoid|should' \
     --include='*.rst' --include='*.csv' --include='*.tsv' \
     docs/rules docs/known_issues.rst
   ```

   in google/skywater-pdk at 7198cf64 matches 125, 43 of them in
   docs/rules' rst files and 2 in known_issues.rst. Many aren't rules
   (headings, a CUP table's "Guideline" cells, "should be rendered like
   the periphery rules" in a todo). A line that an update adds or
   rewords fails until it is answered, which is how a guideline in prose
   that no table flags comes in.

What it can't catch: a guideline in prose that uses none of the four
words, as 5.4's item 3 doesn't ("Do not allow ..."), which only a
reading of an update's diff finds.

*Rejected:* **a list of rule IDs checked into the repository**, which
the test compares with the index: it would be what the index's author
typed, so a rule that the author missed would stay missed, as drm_16's
section 5 gap shows.

### Beside the catalogue, the estimates and layout_coverage.md

- **The catalogue of hazards** stays as it is: a hazard is what a check
  of Ledare's holds, and the index points to it. A row whose check is a
  hazard's is "Has: `<hazard>`", and a hazard whose answer is unchecked
  shows in its rows, which say why.
- **`left_out`** stays the sign-off table's, and the index cites it
  where a check holds a rule in part (MP.6, MP.10). The mapping of MP.1
  to MP.13 onto what holds each, which gf180mcuD_signoff.txtpb's comment
  above `left_out`'s `matching` entries lists, has one owner, the index:
  its rows hold it by rule ID, the passives' answers with it, and its
  test resolves their references. Step 1 replaces that comment by a
  pointer to the index, an edit of a comment, which reruns the file's
  compile alone (commit 333a32fbf). `left_out`'s three `matching` entries stay, as
  the sign-off table says them.
- **estimates.md**: a row whose check or outcome rests on an estimate that
  estimates.md decided says so, "Not yet: estimates.md's ...", until its
  step lands, and then "Has", with the step's merge request: its steps 1a
  to 6 landed after this inventory was first read (commit a333586f9, commit 9b1205e30, commit bb5bacd3c, commit e5cfe60b5,
  Commit e63b4af53, commit 180a69aa2, commit 9e5cdc518), and the rows that rest on them say so. A row whose
  gap estimates.md didn't list, as DMF.4's contact coverage on gf180mcuD,
  named the estimate that a later step added in estimates.md's form
  (G20): the index is where such gaps are found, and the estimates' file
  where their figures live. A reader that Ledare lacks, as a source's
  squares that count how much of its width its contacts span, is a
  proposal of its own, as estimates.md's decision 10 decided for SA and
  SB, not a step here. 14.1.4.1's guidelines on hot carriers, for which
  estimates.md found nothing to base a lifetime on, are G21's, rough
  figures of Ledare's on the guidelines' own forms, as
  [Decisions](#decisions), 8 decided; a drift model stays unchecked.
- **layout_coverage.md** is organised by technique. A row's technique
  part names layout_coverage.md's technique where it has one (Guard
  rings, Dummies, ...), and step 1 adds to that technique's "Checks and
  remaining gaps" cell the rule IDs that it serves, "GF180MCU DFM.9,
  14.3.4 items 4 and 5", which the test holds to the index
  ([Decisions](#decisions), 6).
- **The sign-off table** doesn't change. It says, a line per check, what
  checked a block (signoff.md, decision 9), and a rule isn't a check.

### The decisions that it respects

- **signoff.md's decision 9**: the sign-off table neither lists nor
  counts what the PDK can't support in a block. The index is no table of
  a block, and doesn't change the sign-off table.
- **signoff.md's decision 15**: CO.6iii, Vn.3iii and Vn.4iii are held on
  matched devices, now with their first via1s (commit 5e67809eb), and, since G9, on
  the devices of a block's resistance-critical nets. The index answers
  other nets' cuts and Via2 to Via4 "No, by decision", the broader
  readings measured by G9 ([Decisions](#decisions), 4), and reads
  TCONOVLP on sky130A as the decision reads CO.6iii.
- **signoff.md's decision 5, revised by I5**: a guideline is on by
  default in Guidelines, and fails unless declined with reason and pin.
  G1's PL.3b follows it, whether the package or Ledare checks the case.
- **estimates.md's "An estimate loosens no figure that Ledare holds" and
  "An estimate never changes what a layout draws"**: the index changes
  no figure and no drawing. A row whose answer would be a looser figure,
  as the duty cycle of a gate's excursions (14.1.4.2), stays "not
  possible" with estimates.md's reason. G13 reads the PDK's own 5.3
  item 2 figure, rounded to the grid; its check holds what the default
  drawing draws, so the default does not fail it. The block's opt-out
  is a technique statement, not an estimate decline or override, and
  a child's layout does not read its parent's listing. The G13 MR
  must edit decisions.md's "never changes what a layout draws" entry
  and decisions/pdks_and_tools.md's estimates entries that refuse
  figures drawing reads. This proposal does not change those decisions.
- **"Every PDK answers every hazard of `Signoff`, ..." and its restated
  last sentence, "Ledare never presents a figure that it chose as the
  PDK's"** (estimates.md): Ledare chooses a figure where the PDK gives
  none, and says that it is Ledare's. A guideline without a figure is
  answered by a figure of Ledare's, which a step gives, never "not
  possible" for want of one, and a part that holds a figure says whose it
  is ([Where a PDK gives no figure](#where-a-pdk-gives-no-figure)).
- **estimates.md's "Every gap with any basis gets an estimate, rough
  ones named so"**, with the coordinator's call, decided with it, that
  a check's figure is admitted on any basis: the rows' "not yet" by a
  figure of Ledare's follow from it, and what it leaves out for want of
  any basis stays "not possible".
- **estimates.md's decision 10**: a reader that Ledare lacks is a
  proposal of its own. The index answered the outcomes that waited for
  one so, and built none here; nrs and nrd by the contacts' span, each
  finger's SA and SB, and gf180mcuD's stress by Ledare's estimate, which
  reads them, came so ([diffusion_stress.md](diffusion_stress.md)).
  The extracted cuts' and wires'
  variation has no local figure to read, as that decision says of wire
  mismatch, and its outcomes are "No".
- **decisions/verification.md, "The redundant cuts hold every
  connection to two cuts: ..."**, as commit 725557e22 revised it after this
  inventory was first read: a connection by one cut breaks the rule,
  and on a net, or at a via, that the block states keeps single cuts it
  is a shortfall that the block accepts, which the sign-off table rates
  Not OK. The index answers 7.12's note 2, 7.14's note 3, DMF.3a,
  DMF.3b, 5.3 item 8 and x.18 as that entry reads them; G8, the stricter
  reading, is what commit 725557e22 built.

## The inventory

Every row as of 2026-10-31, at main 5e67809e, from the sources pinned
below, and those that the merges since changed as of 2026-11-02, at main
1acf9994: estimates.md's steps 1a to 6 (commit a333586f9, commit 9b1205e30, commit bb5bacd3c, commit e5cfe60b5, commit e63b4af53,
Commit 180a69aa2, commit 9e5cdc518), the redundant cuts (commit 725557e22, commit d360b33d6) and the same metal (commit 3bfb2c465,
Commit 74cea75a0); and POLYRCD's check, whose first reading named rules that no deck
codes. A part's cell is one of:

- **All**, of an intent alone: the rule holds every device or shape of
  its kind, or its condition is one that a check measures, so that no
  block states it;
- **Has**: what provides it today;
- **No**: not possible, and why; of an outcome, not simulated (below);
- **G*n***: not yet, built by step G*n* of [Later steps](#later-steps);
- **Not yet**: a step or a proposal that another proposal decided,
  which it names.

"Groups" means the schematic's matched groups, at the presets that their
roles ask for (intents.md; decisions/blocks.md, "Blocks declare their
groups at the levels their targets ask for, ..."). A check's figure that
isn't the PDK's says whose it is: "a tolerance of Ledare's own",
"Ledare's estimate", "Ledare's reading".

An outcome's "No" says that no simulation of Ledare's measures what
following the rule buys, so that the row's check holds the rule
instead. It doesn't say that Ledare can't follow the rule: DMF.6's
technique and check are Has, and its outcome is No. Each "No" names one
of these, or, as PL.3b's, what else nothing gives a model of:

- **Yield**: no simulation of Ledare's measures a manufacturing yield.
  Neither PDK's documents read here give a defect density to model one
  by; a gate oxide's is Ledare's estimate, from which 5.3 item 5's row
  alone estimates a yield analytically ([Its answer](#its-answer)).
- **Latch-up**: no source read gives a model of the parasitic thyristor
  through which a latch-up runs, and neither PDK's models have one.
- **Aging**: estimates.md found "no lifetime criterion, drift or aging
  model", and the models don't age.
- **Lithography**: the shapes as printed, a line end's shortening, a
  corner's rounding, a width by its neighbours, an implant's shadow on
  a source or a drain, of which estimates.md's "Orientation and
  lithography" says "No figure found for these processes".
- **Plasma damage**: what charge in processing does to a gate's oxide,
  which no source read models; the deck's antenna rules hold it.
- **Dummy COMP's effect on devices**: what dummy COMP around a channel,
  or none, does to its Ioff (DE.1) and to the STI that CMP dishes in a
  field without it (the openings of 13 and 10.8), which no source read
  models. The fill's coupling is in every block's extraction (G30).
- **Cause unstated**: the source states the rule without its cause, so
  that there is nothing to model.
- **Local variation**: how a cut's or a wire's resistance differs from
  its neighbour's, and how a cut's enclosure changes it: the PDKs give a
  cut's typical and maximum resistance, corners and global spreads, and
  nothing local to vary.
- **By decision**: a basis for a model exists, but a decision, which the
  row names, leaves it out, as no block's spec shows a need.

The sources, as read:
- **GF180MCU**: google/gf180mcu-pdk at de3240d7, whose design manual
  (docs/physical_verification/design_manual/) is the same, file for
  file, as at a897aa30, the `gf180mcu_pdk` that the pinned gf180mcuD's
  nodeinfo.json names; and the pinned PDK's KLayout deck
  (libs.tech/klayout/tech/drc/rule_decks/), for what it codes.
- **SKY130**: google/skywater-pdk at 7198cf64 (2023-05-29),
  docs/rules/: periphery.csv and the periphery-rules.rst made from it,
  assumptions.rst and its tables (assumptions/), layers.rst's tables and
  gds_layers.csv, errors.rst and errors.csv, device-details/, rcx.rst,
  hv.rst and antenna.rst; and docs/known_issues.rst. The descriptors
  cite google/skywater-pdk without a commit, and the pinned sky130A's
  nodeinfo.json names none.

### GF180MCU

#### drm_16, "Rules not coded": the rows that apply

| Rule | What it asks | Intent | Technique | Check | Outcome |
|---|---|---|---|---|---|
| PL.3b | "Poly2 Space on COMP for low active sheet resistivity (guideline)": 0.26 µm for 3.3 V, 0.4 µm for 5 V and 6 V (7.7) | All | Has: the rows' shared regions, 0.52 µm with a contact between each two gates (`source_drain`, mos.py) | Has: the package guideline deck checks straight and compound COMP | No: nothing gives how a region's sheet resistance rises as the space between its gates shrinks; G1's check holds the space |
| PL.10 | "Maximum Poly2 current density": 1 mA/µm (7.7) | All | Has: poly is the rows' heads, which carry a gate's current, and, where a head is contacted at two places, a share of its net's DC current beside the metal, 0.13 µA at most in the blocks (G2); the poly resistor's current is HRES.11's (`resistor_currents`), and its heads' is this rule's | Has: `poly_currents` (G2), each run of poly's current per µm of its width at the DC states, poly meshed in each net's network; a transient's: No, the manual doesn't say whether its figure is an average, an RMS or a peak | Has: the pool's DC currents |
| CO.6iii | Metal1 over a contact by 0.12 µm on every side "for minimum contact resistance variation" (guideline, 7.12) | Has: groups, each device's contacts (decision 15), and each device that carries a net that a block states resistance-critical (`ResistanceCritical`; G9). Other nets: No, by decision: a block states the nets whose cuts' variation matters (decisions/schematics.md, "A block states its resistance-critical nets, ...") | Has: the rows and the resistors draw 0.12 µm over those devices' contacts (`Tech.matched_enclosure`). Others: as the intent | Has: `matched_cuts`, those devices'; every contact, by the package guideline deck, which checks this entry in full | No: local variation, as the legend's: no source gives a cut's local variation, or how its enclosure changes it, GF180MCU a contact's and a via's typical and maximum resistance alone and SKY130 corners and global process spreads (`ic_res` among them). A variation of the extracted cuts could show only that more cuts average better, which the redundant cuts hold (G8), not what the enclosure buys |
| Vn.3iii | Metal*n* over a via by 0.12 µm on every side "for minimum Vian resistance variation" (guideline, 7.14) | Has: groups and resistance-critical nets' devices, every via1 on the Metal1 that joins their contacts (commit 5e67809eb; G9). Other via1s: No, as CO.6iii's other nets. Via2 to Via4 on a matched device's nets: No, by decision: measured, their figure no longer drew 7 of 30 gf180mcuD layouts and grew the double tail by 15.6 %, for cuts that carry a device's current through many in parallel (decisions/verification.md, "A matched device's vias above its first via1s keep ...") | Has: the lowering draws those via1s' pads at 0.12 µm (decisions/routing.md, "A matched device's first vias, ..."). Others: as the intent | Has: `matched_cuts`, on those via1s; every via, by the package guideline deck, which checks this entry in full | No: as CO.6iii |
| Vn.4iii | Metal*n+1* over a via by 0.12 µm on every side, as Vn.3iii (7.14) | As Vn.3iii | As Vn.3iii | As Vn.3iii. The package guideline deck checks this entry in full | No: as CO.6iii |
| HRES.11 | "Maximum current density of Poly2 resistor (mA/um)": 1 (10.3) | All | Has: a resistor's width and number of strips are its parameters | Has: `resistor_currents`, at the DC states. A transient's: No, the manual doesn't say whether its figure is an average, an RMS or a peak (decisions/verification.md, "The resistor current check") | Has: the pool's DC currents |
| PRES.8 | "Maximum current density of Poly2 resistor (mA/um)": 1 (10.1), of the P+ poly resistor, which `poly_p` draws (ppolyf_u, estimates.md's step 6, commit e5cfe60b5) | All | Has: as HRES.11 | Has: `resistor_currents`, at the DC states. A transient's: No, as HRES.11 | Has: the pool's DC currents |
| G.MIMTM | "There cannot be any sensitive matching analog circuitry underneath MIM" (guideline, 10.4.2, option B, gf180mcuD's) | Has: groups from moderate up (`NoMimAbove`) | Has: the block's placement; no rule of placement keeps a MIM off a group's gates, and the check finds one there | Has: the matching test's "no MIM above", on transistor and resistor groups. A capacitor group's: doesn't apply, its members being the MIMs that the guideline keeps circuitry from under | Has in part: the extraction gives the plates' coupling to the nets below. Of another cause: No, the guideline gives none |
| MIMTM.12 | "For MIM need to identify its' length and width, use MIM_L_MK to mark MIM capacitor's length"; drm_16: "Commented (not coded by default). Caught by LVS" (10.4.2) | All | Has: MIM_L_MK on every top plate, 0.1 µm deep along its edge at the start of its length, across its width, as the PDK's MIM generators draw it (G18; `length_marker`, passives.py) | Has: the package's own MIMTM.12, a top plate without a whole edge on MIM_L_MK; LVS, which compares each capacitor's size as Magic extracts it from its plates; and a test that the PDK's KLayout LVS deck extracts Ledare's MIM at its drawn area and perimeter, and none without the marker (foundry_lvs_test.py) | Has: the MIM's model at its drawn size |
| LU.7 | "Maximize the number of contacts in the substrate and well taps", more than 3 % of the channel area (guideline, 14.3.1) | All | Has: tap rows, whose strips hold as many cuts as fit, and as many rows of contacts as a block states, `tap(..., contact_rows=n)`, for a region that one row leaves short (decisions/rows.md; G17) | Has: `tap_contacts`, per region (decision 14) | No: latch-up, as the legend's |
| LU.8 | "Butted substrate contact to source is always the best for latch-up immunity wherever possible" (guideline, 14.3.1) | Has: the rows that a block states butted, and the devices whose butted taps it declines, with why (G3) | Has: a tap butted against each outer end of a row's diffusion that is a source on its bulk, `row(..., butted=True)` (decisions/rows.md) | Has: `butted_taps`, each of a block's devices at a row's outer end, its source on its body, where the rows can butt a tap; `Layout.finish`, the rows' butted taps against their statements | No: latch-up, as the legend's |
| LU.9 | "All Nwell taps shall be connected to respective most highest Potential" (guideline, 14.3.1) | All | Has: a PMOS's body on its port's net, as the schematic draws it | Has: `well_bias` (decision 6) | Has in part: the bias, which the simulations give each body as the circuit draws it, as 14.3's junction voltages. The latch-up itself: No: latch-up, as the legend's |
| LU.10 | "All Psub shall be connected to their respective lowest potential" (guideline, 14.3.1) | All | As LU.9, the substrate | Has: `well_bias` | As LU.9 |
| DE.1 | NDMY and PMNDMY "shall be drawn only if necessary (for example for certain critical RF circuit area where RF coupling is critical)", as dummy COMP around devices "maintains the better Ioff performance"; 10.8's opening: "There shall be intended minimal use of NDMY layer in active transistor areas so as to provide better STI process margins and active transistor performance" | Has: the block's statement of its fill-sensitive areas, `Layout.exclude_fill(*members, why=...)`, its reason the necessity that the rule asks for; none by default, as the rule asks for none but where needed (G16) | Has: NDMY over every MIM's bottom plate, a unit's too, for DCF.1a (passives.py), and NDMY and PMNDMY over each stated area, its members' bounding box as drawn (layout.py) | Has: `Layout.finish` (fill_exclusion.py): NDMY covers every MIM's bottom plate and each stated area, PMNDMY each stated area, and neither anything else | Has: the RF coupling that the exclusion is for, in the specs' simulation of the block's extraction with its own fill, extracted floating, and once of the cdac with and without its exclusion: on sky130A, without it, 706 squares of its own fill where 225, its DNL 4.61 mLSB where 5.10, its INL 3.43 mLSB where 3.56 and its gain 0.9824 where 0.9809, against limits of 50 mLSB and 0.97; on gf180mcuD its own fill has no room in the array either way, 6 µm from its capacitors (DM.8), and without the statement its units' NDMYs, nearer each other than 20 µm, fail DE.4 262 times. A device's Ioff by the dummy COMP around it: No, dummy COMP's effect on devices, as the legend's |

The rows that name a section:

| Rule | Answered by |
|---|---|
| 10.6.2, "Matched pair layout guidelines" | MP.1 to MP.13, in [10: analog devices and matched pairs](#10-analog-devices-and-matched-pairs) |
| 11.0, "SCRIBE LINE & GUARD RING GUIDELINES (Except Guard Ring design rule check)" | Today's section 12, the chip's ([Sections that don't apply, and the chip's](#sections-that-dont-apply-and-the-chips)) |
| 13.0, "RELIABILITY GUIDELINES (Except Latchup rules)" | Today's section 14, in [14: reliability](#14-reliability) |

#### drm_16: the rows that don't apply, and the chip's

| Rule | What it asks | Answer |
|---|---|---|
| DN.Note1 | Both 3.3 and 6 V transistors are not allowed in the same DNWELL | Doesn't apply: the descriptor's layout has no DNWELL |
| LPW.4 | An LVPWELL resistor covered by RES_MK | Doesn't apply: no DNWELL, which LPW.5 asks an LVPWELL resistor to be in, and no resistor class of LVPWELL; the LVPWELL that Ledare draws is an N+ diode's p-well (G15) |
| NW.7 | An n-well resistor covered by RES_MK | Doesn't apply: no resistor class of n-well; the resistor classes, `poly_high` and `poly_p`, are of poly |
| DF.1b | "Width with low sheet resistivity (guideline)", a COMP resistor, 0.3 µm | Doesn't apply: no resistor class of COMP |
| DF.15a | NCOMP inside DNWELL and Dualgate only on 6 V VDD | Doesn't apply: no DNWELL, no Dualgate |
| DF.15b | NCOMP inside DNWELL outside Dualgate only on 3.3 V VDD | Doesn't apply: no DNWELL |
| DV.4 | "Circuits covered by Dualgate layer will have 6V gate oxide for 6V operation" | Doesn't apply: a definition, and the descriptor's layout has no Dualgate, so no block draws a 5 or 6 V device (the `thick_oxide` class has no layout; no block in blocks names it) |
| Vn.5 | "Vian stack over contact is permitted (allowable rules)" | Doesn't apply: it permits, and asks nothing of a layout |
| LRES.8 | Maximum current density of the N+ poly resistor | Doesn't apply: no LRES class |
| MIM.12 | MIM_L_MK, option A | Doesn't apply: option A's; gf180mcuD draws option B ("The MIMTM rules (option B on five metals: Metal4 and FuseTop ...)", the descriptor), whose MIMTM.12 has its row |
| G.MIM | "There cannot be any sensitive matching analog circuitry underneath MIM", option A | Doesn't apply: option A's. G.MIMTM, option B's, says the same and has its row; the matching test's "no MIM above" cites both (matching.py) |
| O.SB.13 | "Min Salicide block overlap with poly2 = 0" | Doesn't apply: 10.10's rule for OTP cells under OTP_MK, which the descriptor's layout doesn't have. drm_16 gives O.SB.12's text under O.SB.13's name |
| O.SB.5b_MV | "Min. space from salicide block to unrelated Poly2 on COMP = 0" | Doesn't apply: as O.SB.13, the 5 V OTP figure (`otp_mk.rb`: "Rule O.SB.5b_MV is not a DRC check") |
| O.SB.15b | "Min space from unsalicided Poly2 to unrelated Nplus/Pplus along Poly2 line = 0" | Doesn't apply: as O.SB.13 |
| 14.7.3.6 | "For multiple slots that spans the metal width, slots should be staggered" (today's MSLOT.6) | Doesn't apply: the descriptor's layout has no slot mark layers (Metal1_Slot, ...), and the deck's MSLOT.1 fails metal wider than 30 µm without them |
| CUP.4, CUP.7a-b | Circuit under pad, "Omitted (Guidelines)" | The chip's: pads |
| GR.9, GR.10 | The seal ring's vias and contacts | The chip's: the seal ring |
| LVESD.2, HVNESD.2, HVPESD.2 | An ESD transistor's fingers of one channel length | The chip's: ESD devices (14.4) |
| DCF.2a, DCF.3, DCF.7a, DCF.7b, DCF.7c, DCF.7d, DCF.9, DCF.10 | Dummy COMP fill | Held by each block's own fill, the PDK's scripts', which draw it so (G30); the scribe line, frame and pads the chip's (DCF.7a to DCF.7d, DCF.9) (13.1) |
| DPF.2a, DPF.3, DPF.7, DPF.10 | Dummy poly fill | Held by each block's own fill, the PDK's scripts', which draw it so (G30); the scribe line the chip's (DPF.7) (13.2) |
| DM.2a, DM.9, DM.10 | Dummy metal fill | Held by each block's own fill, the PDK's scripts', which draw it so (G30) (13.3) |

#### 5.1 and 5.2: shapes to avoid, and better layouts

The manual: "for better manufacturability and better yield performance it
is always better to follow certain good practices of layout".

| Rule | What it asks | Intent | Technique | Check | Outcome |
|---|---|---|---|---|---|
| SH.1 | No circular or arched COMP, poly or metal | All | Has: every shape is a rectangle (`Shape`, ledare/layout/cell.py) | Has: the same; no other shape can be drawn. The package guideline deck checks this guideline in part; the ledger indexes its remaining cases | No: yield |
| SH.2 | No acute angles in COMP, poly or metal | All | Has: as SH.1 | Has: as SH.1. The package guideline deck checks this guideline in part; the ledger indexes its remaining cases | No: yield |
| SH.3 | No COMP wider on one side of a gate than the other | All | Has: no gate of the rows crosses a step: they share diffusion between groups of two finger widths only where a row's `~` marks them, stepped between their gates, a diffusion end's length from the wider and poly's space to diffusion from the narrower (`mos_row`), which `Layout.finish` checks (`techniques.unmarked_sharing`); a block's own `Layout.add` could draw otherwise | Has: package guideline deck reports a COMP width step under a Poly2 gate or on its edge, the figure's step; none past the gate, where the manual states no distance | No: lithography, as the legend's; the models take W as drawn |
| SH.4 | No tapered COMP or poly where they intersect | All | Has: the rows' rectangles; a step at a gate only by `Layout.add` | Has: package guideline deck checks angled edges in the intersection | No: as SH.3 |
| SH.5 | No poly bends in active "if accuracy of transistor width is important and also in analog blocks" | All | Has: the rows' gates are straight rectangles across their diffusion | Has: the package guideline deck reports bends inside COMP; PL.6 holds 90° bends as mandatory | No: lithography, as SH.3's: the transistor's width as printed at a bend, which the models take as drawn |
| SH.6 | No U-shaped COMP, "especially when X <1.0um and/or Y<0.5um" | All | Has in part: the rows draw each tap as a rectangle, and each run of diffusion as rectangles, stepped between two gates only where a row's `~` marks them (as SH.3). No, where a `~` marks each side of a group narrower than both its neighbours, as a dummy switch between two switches on its node (`M1 ~ MD1 ~ M2`): it merges into a U, the narrower width under the wider between the steps, a notch as wide as the narrower gate and poly's space to diffusion either side (0.48 µm at a 0.28 µm gate), which the designer states; rectangles of `Layout.add` could merge into a U too | Has: `u_shaped_diffusion`, every U of a block's own diffusion and taps, the shallow ones too, which a block declines with its reason; the package guideline deck checks pictured U notches whose walls reach their mouth | No: yield |
| SH.7 | Avoid the pictured closed COMP ring forming transistors, more importantly when X or Y is less than 5 um | All | Has in part: the manual's figure is a ring of COMP crossed by gates, which the rows don't draw: each row's diffusion is a run of rectangles, stepped between two gates only where a row's `~` marks them (as SH.3). No, where SH.6's U is marked: a gate on each of its arms and on its floor is the open ring that the package's check reads, which the designer states; a block's own `Layout.add` could draw a ring | Has: package guideline deck checks the pictured closed ring and an analogous open U with a gate on each arm and the floor | No: as SH.3 |
| SH.8 | No contact on a narrow COMP tab beside a transistor's COMP | All | Has: the rows' contacts stand in their source and drain regions, and taps are rows of their own | Has in part: the package guideline deck checks orthogonal contact appendices with a 0.36 to 0.50 µm neck; diagonal appendices remain in the ledger | No: yield |
| SH.9 | No resistor heads shared between strips of different widths, or contacted by one contact: "Fill whole width of resistor by contacts" (in images/sh9.png alone) | All | Has: each strip has heads of its own, contacted across its width, "one slot, or as many squares as fit" (passives.py) | Has: package deck flags width steps and incomplete contact columns; LVS each strip's device and its heads' nets, Ledare's and the PDK's KLayout deck each extracting a strip as a device of its own on its resistor's nets (G27, `foundry_lvs_test`) | Has: the models' heads (`heads_in_model`) |
| DMF.1 | Bus routing: 45° corners better than 90° | All | No: Ledare draws rectangles alone | Has in part: the package guideline deck reports two or more square-turn bus lines, including touching rectangles and unequal pitch; unpictured shapes lack a source criterion | No: yield |
| DFM.2 | Several lines: "Avoid minimum line width and space if there is a space" | All | Has: the layout draws two nets' metal at Ledare's relaxed space, 10 % above the least, rounded up to the grid (`Tech.drawn_space`), by default, so that a least-width pair stands further apart than the least; G13 widens least-width lines up to it, and a DFM.2 pair by the largest grid step that fits. A block states `least_spaces` or `least_widths` with a reason; a via's second cut that fits only at the least stands there | Has: G13's check of the finished cell finds each pair of two nets' metal nearer than the relaxed space, and each least-width line with room for 10 %, Ledare's reading of GF's 5.3 item 2; one that a statement, a second cut or the pass's outcome doesn't explain fails the block. The package guideline deck checks DFM.2; sign-off names a stated opt-out and its reason. The ledger indexes remaining package cases. | Has: the extraction's resistance and coupling |
| DMF.3a, DMF.3b | "Multiple contacts and via better than the single one" | All | Has: the lowering fills as many cuts as fit at a contact's via (commit 8995a488c), and a tap's strips (decisions/rows.md), and two cuts at every other via where its solve finds room (commit 725557e22). Single cuts: on the nets and at the vias that a block states, with why (`single_cuts`, commit 725557e22, commit d360b33d6) | Has: `redundant_cuts`, every connection two cuts, a block's stated single cuts each Not OK (commit 725557e22). The package guideline deck checks this guideline in part; the ledger indexes its remaining cases | Has: the electromigration check, per cut. Opens: No, yield |
| DMF.4 | Source and drain contacts: a column across the region is best, corner contacts the worst | All | Has: a column of contacts in every source and drain region (mos.py) | Has: `contact_coverage`, against Ledare's rough estimate in DMF.4's own form: each source or drain's widest stretch along its gate that no contact reaches, at most 0.305 µm, what a centred column at CO.2a's space leaves past its end, so that corner contacts on a region over 0.595 µm fall short, and a centred one where a second fits with room to spare, over 0.83 µm ([Decisions](#decisions), 7) | Has: each transistor's nrs and nrd, which the extraction writes from its layout and the models read with their rsh (7 Ω a square on gf180mcuD's), count how much of its width its contacts span, Ledare's estimate in BSIM4's geometry forms: a column's distance from the gate, and the spreading along each stretch of the width that its cuts don't reach (decisions/verification.md, "A transistor's nrs and nrd are ..."), so that a contact at a 2 µm region's corner gives it about 7.2 Ω, against 0.58 Ω for a column as far from the gate (proposals/done/diffusion_stress.md) |
| DMF.5 | Poly contacts and vias on a pad wider than their line | All | Has in part: the rows' heads are poly pads wider than the gates. G13 pads each cut that Ledare generates at the end of a line at most twice the cut's width, on the conductors that the deck reads (poly at a contact, both metals at a via), where room allows: mirrored groups all or none, a poly pad PL.5a's space from COMP. A pad that would leave a notch beside more of its net is drawn with the net's metal filling the room between them, where the fill keeps the rules, a mirrored pair's and a matched group's pads filled alike or not at all. `no_end_pads` and `no_notch_fill` state a scoped reason. No, by the decision to fill a notch with one rectangle between metal that its layer already joins (decisions/layout_library.md, "G13 fills with a net's metal the notch ..."), for a pad whose notch stands at a corner, or over a run narrower than a line, where that rectangle would leave a narrow corner or a line under the least width, or beside metal of its net that only other layers join to it: the pad stays out, with that reason, though wider L-shaped metal could close some of those corners; nor for a cut drawn with `Layout.add`, which remains the block's answer. | Has in part: the package guideline deck checks narrow end landings for a pad wider by the cut's PDK enclosure; branched or oblique terminals remain visual. Sign-off rates a finding on a generated landing Not OK with the blocker that G13 recorded at its cut, no room, a notch that no fill closes or a pad left out to keep a mirrored pair or a matched group alike, which doesn't fail the block, and fails one with no recorded blocker, as Ledare's reading and the deck's differ; a `no_end_pads` or `no_notch_fill` statement's are Not OK with its reason. The ledger indexes package cases. | No: yield |
| DMF.6 | A gate's end cap longer than the least (Y2 > Y1) | All | Has: G13 lengthens a gate's end cap past its diffusion from PL.4's least, 0.22 µm, to 0.245 µm where room allows, by default: mirrored groups all or none, a matched group's fingers all or none, other nets' poly, cuts and pins, PL.5a's space from COMP and the other implant's space from a gate's poly kept. `least_end_caps` states a scoped reason | Has: G13's check of the finished cell finds each end cap left at the least with room for Ledare's figure, the low end of 5.3 item 2's 10 % to 20 %, rounded up to the grid: Not OK with the outcome that the pass recorded, or a `least_end_caps` statement's reason; one that nothing covers or explains fails the block | No: lithography, the line end's shortening, as the legend's |
| DFM.7 | Two transistors on one poly gate: the space from their joining poly to COMP "slightly bigger than minimum" | All | Has: the rows draw the poly that joins gates at their heads 10 % further from COMP than the least, PL.5a's 0.1 um to 0.11 um (`Tech.relaxed_space` of poly and diffusion), by default; a block states `least_spaces(layers="poly")` with a reason, before its rows, to keep the least, which the sign-off's "Relaxed poly-to-diffusion space" rates Not OK with its reason | Has in part: the rows' tests hold their heads and field poly at the relaxed figure, and DRC the least. A finished cell's poly to COMP: No, by decision: the rows draw it by `Tech.drawn_space` alone, which a check of the cell would only read again | No: yield |
| DFM.8 | No field poly at the least space where an active contact is near | All | Has: the rows draw field poly 10 % further from COMP and taps than the least, 0.1 um to 0.11 um (`Tech.relaxed_space` of poly and diffusion), by default; a block states `least_spaces(layers="poly")` with a reason, before its rows, to keep the least, which the sign-off's "Relaxed poly-to-diffusion space" rates Not OK with its reason | Has in part: the rows' tests hold their heads and field poly at the relaxed figure, and DRC the least. A finished cell's poly to COMP: No, by decision: the rows draw it by `Tech.drawn_space` alone, which a check of the cell would only read again | No: yield |
| DFM.9 | Substrate taps: a ring around a device is the most effective, a single tap is to be avoided | Has: the block's statement of the rows that a ring surrounds, `ring(...)`, as a ring is the block's choice (G6) | Has: tap rows beside the device rows (layout b), and a ring of taps around the rows that a block states, closed in diffusion and metal (layout d; decisions/rows.md, "A block states a guard ring around rows, ...") | Has: `tap_distance` and `tap_contacts` hold what the taps serve; `Layout.finish` a stated ring closed, of its rows' region's type; `guard_rings` its contacts and room. A row without a ring is no finding: the guideline ranks a ring best and avoids only a single tap, which the rows' tap rows never draw | No: latch-up, as the legend's |
| DFM.10 | Matched devices: a contact at a region's corner raises its drain resistance | Has: groups, at every preset (`SameContactPositions`) | Has: a column of contacts in every region | Has: the matching test's same contact positions, at every preset (G9): each member's sources' and drains' contacts, apart: their number equal, and their offset from the middle of its gate's width, widest stretch without one and nearest and farthest distances from the gate within 10 nm, compared with the others' as whole distributions per unit, a tolerance of Ledare's own, which a corner contact on a pair at MP.9's least width, 0.44 µm, 40 nm off centre, falls short of; and `contact_coverage`, DMF.4's estimate, which a corner contact on a region over 0.595 µm along its gate falls short of | Has: each matched member's nrs and nrd, as DMF.4's, so that a member whose contacts stand farther from its gate, or at its region's corner rather than across it, shows its higher drain resistance after layout |
| DFM.11 | Dense logic: the wider transistor's gates further apart where widths differ along a diffusion | All | Has: where a row's "~" marks neighbours of two widths, their shared region steps a diffusion end's length (`Dimensions.end`, 0.44 um) from the wider gate, 10 % longer by default (`Tech.relaxed_step_end`, 0.44 um to 0.485 um on gf180mcuD), and poly's space to diffusion (PL.5b's 0.1 um, drawn at 0.11 um) from the narrower, the wider gate the further from the step, as the manual's layout c; Layout.finish checks both distances at the least (`techniques.unmarked_sharing`); `least_spaces(layers="diff")`, stated before the rows, keeps a block's steps at the least with its reason, which the sign-off's "Relaxed step gate end" rates Not OK | Has in part: the package guideline deck reports closer gate spacing at the wider active region for sheared and constant-width jogged gates on rectangular COMP. The package also reads the W1/W2 words as straight gate pairs across stepped COMP, including heads and both-edge steps, or one jogged pair across separate COMPs. Both axes are checked. The rows draw Ledare's farther-apart figure, the low end of the PDK's 5.3 item 2 range (`relaxed_step_percent`). The ledger records unpictured topologies. | No: yield |

#### 5.3: other DFM guidelines

| Rule | What it asks | Intent | Technique | Check | Outcome |
|---|---|---|---|---|---|
| 5.3 item 1 | "Minimum design dimensions should only be used to decrease chip size or improve device performance" | All | Has: G13 widens minimum-width metal lines, relaxes the metal's enclosure of cuts and lengthens gates' end caps where room allows, and the layout draws two nets' metal, and the rows' poly to COMP and steps, beyond the least by default (`Tech.drawn_space`); a block's statements keep the least, each with its reason | Has: G13's check of the finished cell finds metal widths, cut enclosures and gate end caps with room left at the least, and two nets' metal nearer than the relaxed space; one that nothing explains fails the block | No: yield |
| 5.3 item 2 | "When circuit density is not limited by these rules, increase the minimum line and space values by 10% to 20%" | All | Has: G13 draws metal lines at least 10 % wider, rounded up to the grid, where room permits, and the layout draws two nets' metal 10 % further apart than the least space by default (`Tech.drawn_space`), the cell growing where it must; `least_widths` and `least_spaces` state a scoped reason, the PDK's own exception; pictures can state `width` and `spacing` | Has: G13 checks a least-width metal line with room for the figure, and each pair of two nets' metal nearer than the relaxed space, naming 10 % as Ledare's reading of the PDK's 10 % to 20 %; a pair that no statement or second cut explains fails the block | Has in part: the extraction's resistance and coupling; yield: No |
| 5.3 item 3 | "Where interconnect is not limited by these rules, relax the Metal overlap-of-contact and via by 10%-20%" | All. Matched cuts: groups and resistance-critical nets' devices | Has: matched devices' contacts and first via1s, and those of resistance-critical nets' devices, at 0.12 µm. Elsewhere: G13 grows a cut's metal past its least enclosure by 10 %, rounded up to the grid, where room allows, by default, not over a pin of its net, where a parent lands: mirrored groups all or none, a matched group's alike. `least_enclosures` states a scoped reason | Has: `matched_cuts`, those devices' cuts at CO.6iii's 0.12 µm. Elsewhere: G13's check of the finished cell finds each cut whose metal stays short of Ledare's figure, the low end of 5.3 item 3's 10 % to 20 %, rounded up to the grid, with room for it: Not OK with the outcome that the pass recorded, or a `least_enclosures` statement's reason; one that nothing covers or explains fails the block | No: as CO.6iii |
| 5.3 item 4 | "In applications where DC voltage drops are critical, avoid using narrow poly2 or diffusion lines" | All: `narrow_poly` (G2) holds every run of poly whose DC drop is 1 mV or more, Ledare's rough estimate of a critical one, with no statement; the symmetry test's drops besides, where a group asks for them | Has: a device's diffusion is its fingers'; poly carries no wiring but a gate's head, which carries a share of its net's DC current beside the metal where it is contacted at two places, and a poly resistor's heads | Has: `narrow_poly`, each run of poly whose DC drop between its ends is 1 mV or more (`estimated_narrow_poly_drop`), poly meshed in each net's network, by its narrowest width against Ledare's rough estimate, twice PL.1's least, after MP.9's "2 or 3X" (`estimated_narrow_poly`); diffusion carries its finger's current alone | Has in part: the extraction's resistances at the nominal sheet resistance. The local increase that it warns of: No, nothing read gives a model of it |
| 5.3 item 5 | "Avoid using large gate oxide areas as decoupling capacitors. Follow the antenna ratio rules" | All | Has: a MOSFET as a capacitor is a block's choice; no class of MOS capacitor (layout_coverage.md, "MOS capacitors and varactors") | Has: `mos_capacitor_area`, the gate area of a block's MOSFETs wired as capacitors, together, against Ledare's rough estimate, 10000 um^2, from a gate oxide's defect density and a yield loss of Ledare's (G19). Antenna: Has, the deck (`antenna`) | Has in part: by Ledare's estimate, analytical, not a simulation: the yield loss that the Poisson yield, exp(-D0 A), gives the gate area that the check measures, at a gate oxide's defect density of 0.1 a cm², Ledare's (`estimated_mos_capacitor_area`); the check's figure, 10000 µm², sets that loss at 1e-5. Nothing computes the yield: the check reports the area, the figure and their ratio. Antenna: No, plasma damage, as the legend's |
| 5.3 item 6 | "Avoid long parallel routing of intra-layer metal lines" | Has: `Sensitive` and `Aggressor` (intents.md) | Has: pictures' spacing and shields | Has in part: `Spec.coupling`'s limits, from extraction, where a block declares them, which hold the coupling that the rule is for. A run's length: No, by decision: the layout draws two nets' metal at Ledare's relaxed space, which leaves a run at the least only where a block states `least_spaces` or a via's second cut fits only there, which the sign-off rates Not OK, and the coupling, not the length, is what the rule is for | Has: the extracted coupling, in the spec after layout |
| 5.3 item 7 | "Use top-metal as power supply, ground, and bus signal and global interconnect" | Has in part: the ports' `supply` and `ground` roles, which the schematic states. The rest is the chip's: the top metal's use for global wiring | Has: pictures choose each run's layer | Has: the electromigration check; and G28's line in the Guidelines part of a block with a port of supply or ground, OK where its spec states a limit after layout on a drop of its supply or ground that holds it (`holds=SUPPLY_WIRING`, as the power switch's `drop_budget`), Unchecked where it states none | Has: the extraction's resistance, the drops and the electromigration check |
| 5.3 item 8 | "Use as many redundant contacts and vias as possible" | All | Has: as DMF.3a | Has: `redundant_cuts` and the electromigration check | Has: the electromigration check per cut; opens: No, yield |
| 5.3 item 9 | Dummy poly and metal fill by the designer where densities are below the minimums | | | | The chip's: density, which `decks=all,-density` leaves out (`left_out`), and the fill beyond the blocks; each block carries its own, the PDK's scripts' (G30) |
| 5.3 item 10 | Labels and logos obey the design rules | | | | Doesn't apply: no block draws a logo; a cell's labels are its pins' text |

#### 5.4: essential guidelines for analog design

| Rule | What it asks | Intent | Technique | Check | Outcome |
|---|---|---|---|---|---|
| 5.4 item 1 | "For all type of analog resistors follow relevant resistor rules rather than standard layer/routing rules" | All | Has: the descriptor's HRES and PRES rules draw `poly_high` and `poly_p` (passives.py) | Has: the deck's HRES and PRES rules | Has: the resistor's model |
| 5.4 item 2 | "Use small Nplus/Psub diode ... to the top metal lines connected to MIM/Gate Oxide capacitors, for the protection of PID", polarity reverse in normal operation | All | Has: the N+ diode in the substrate, the class `ndiode` (diode_nd2ps_03v3), and the P+ diode in an n-well, `pdiode`, which a block adds on a gate's net and `Layout.diode` draws with its tap and DIODE_MK (layout_coverage.md, "Diodes"); authored routing can take a gate's wire up a layer (layout_coverage.md, "Antenna protection") | Has: the PDK's antenna deck, as the DRC package's patches fix it, checks ANT.14 and ANT.15 on the MIM's own plates and credits a diode's COMP by ANT.16 (`antenna`); and `diode_bias` holds each diode reverse-biased, ANT.16's rule, at the DC states and over the activities, its anode at most the core NMOS's or PMOS's forward bias above its cathode, Ledare's rough estimate as the voltage check holds it (G15) | No: plasma damage, as the legend's |
| 5.4 item 3 | "Do not allow any unrelated metal/poly2/salicided diffusion routing above or below the precision matching components (resistors, capacitors and transistors)" | Has: groups at precise | Has: `clear` rows and placement, and `same_metal(..., coverage="none")`, which the lowering's solve holds, keeping all metal off a transistor group's gates (commit 3bfb2c465); no row draws another net's poly or diffusion over or under a device, and what crosses a strip or a plate, or stands under a plate, is the block's placement and pictures, which the matching test holds, though the lowering keeps no via's pads off a matched strip (proposals/framework_feedback.md, "The lowering keeps no via's pads off a matched strip") | Has: the matching test's "no unrelated conductors" (precise, G4), other nets' metal, poly and diffusion over or under a group's gates, strips and plates, at most 1 % of their area, a tolerance of Ledare's own | Has in part: the extraction's coupling. Stress and passivation: No, nothing read gives a model of them |
| 5.4 item 4 | "For better resistor accuracy, it is better to use wider and longer resistors" | Has: groups | Has: a resistor's width, length and strips are parameters | Has: G28's line in the Guidelines part of a block with a resistor, OK where its spec states a limit that holds it (`holds=RESISTOR_SIZE`), on the spread of Monte Carlo samples that its resistors' mismatch gives what its use requires, which prices a resistor's area by its spread, as the voltage divider's ratio (estimates.md's step 2, commit bb5bacd3c), Unchecked where it states none | sky130A: Has, Monte Carlo varies res_high_po. gf180mcuD: Has, Monte Carlo varies `poly_high` by Ledare's estimate (estimates.md's step 1a, commit a333586f9) and `poly_p` by GF's own figure (its step 6, commit e5cfe60b5) |
| 5.4 item 5 | For matching, "refer to the device mismatch guidelines in the design rule document and the device characterization report" | Has: groups | Has: the rows of 10.6.2 below | Has: the matching test | Has: Monte Carlo from the models, and gf180mcuD's MIM by Ledare's reading of GF's matching figure (the descriptor; estimates.md, "The principle, restated"). gf180mcuD's resistors: as item 4 |

#### 7 and 8: notes on the rule pages

| Rule | What it asks | Intent | Technique | Check | Outcome |
|---|---|---|---|---|---|
| 7.7 note 2 | Dummy poly2 fill: "customer needs to mark out areas of circuit which are sensitive to parasitic capacitance and do not want dummy poly2 fill generated", and "Customer need to separate circuit Metal1 and Metal2 from dummy metal", by 4.1's datatypes (4.1 note 4) | Has: as DE.1, the block's statement being the mark that the note asks the customer for | Has: PMNDMY, which excludes dummy poly2 and dummy metal, with NDMY, over each area that a block states (layout.py). Circuit metal: Has, a block draws its metal in the descriptor's drawing datatypes, never a dummy's | Has: as DE.1 | Has: the parasitic capacitance that the exclusion keeps from a stated area, in the specs' simulation of the block's extraction with its own fill, extracted floating, and once of the cdac with and without its exclusion: on sky130A, without it, 706 squares of its own fill where 225, its DNL 4.61 mLSB where 5.10, its INL 3.43 mLSB where 3.56 and its gain 0.9824 where 0.9809, against limits of 50 mLSB and 0.97; on gf180mcuD its own fill has no room in the array either way, 6 µm from its capacitors (DM.8), and without the statement its units' NDMYs, nearer each other than 20 µm, fail DE.4 262 times |
| 7.12 note 2 | "For better yield and reliability try to avoid single contacts on any layer" | All | Has: as DMF.3a | Has: `redundant_cuts`, as DMF.3a's (decision 19) | Has: the electromigration check per cut; opens: No, yield |
| 7.14 note 3 | "For better yield and reliability try to avoid single vias on any layer (put multiple)" | All | Has: as DMF.3a | Has: as 7.12 note 2 | As 7.12 note 2 |
| 8.0 notes | Repairs of an antenna: a diode on the gate's net, or a jump to an upper metal near the gate | All | Has: authored routing can jump a gate's wire up a layer, and a block adds a diode on the gate's net (`Layout.diode`), which the decks credit by its area | Has: the deck's antenna rules (`antenna`) | No: plasma damage, as the legend's |

#### 10: analog devices and matched pairs

10.6 applies its guidelines to matched MOS transistors, BJTs, capacitors
and resistors (10.6.1). The matching test holds groups of transistors by
their fingers and of resistors and capacitors by their strips and plates
(decisions/verification.md, "A group of resistors or of capacitors is
measured by the same rules, ..."), and names a group of instances "not
checked". Each row answers transistors first, then resistors and
capacitors; what holds each for transistors, gf180mcuD's sign-off file's
comment above `left_out` listed too until step 1 made it a pointer here
([above](#beside-the-catalogue-the-estimates-and-layout_coveragemd)).

| Rule | What it asks | Intent | Technique | Check | Outcome |
|---|---|---|---|---|---|
| 10.6, notes | "Layout engineers shall consult the circuit design engineer to identify which device pairs are critical for matching"; systematic mismatch's causes; bigger L and W for random mismatch | Has: groups | Has: the rows mark a matched group's devices (`Group.matched`) | Has: the matching test reads the groups | Has: Monte Carlo and gradients, on transistors |
| MP.1 | "Matched pair device layout shall be exactly identical to each other" | Has: groups | Has: the circuit's validation (one polarity, cell, finger width and length; a passive's cell, width and length: `_unit` and `_check_group`, ledare/circuit/validate.py), the rows, and a row of resistors' strips and a capacitor's plates of one size (passives.py) | Has: the validation and "unit devices" (minimal): every finger, strip or plate of one size, and a strip's heads of the same cuts; the well under them, MP.13's "same well" | Has: Monte Carlo |
| MP.2a | Same dimensions; a ratio of 1:n of unit cells of one size | Has: groups | Has: the schematic's finger size, count and multiplier. Passives: unit strips and unit capacitors (layout_coverage.md) | Has: "unit devices" (minimal), on fingers, strips and plates | Has: Monte Carlo; LVS compares sizes |
| MP.2b | Avoid 1 finger against n, and one finger of n against the rest | Has: groups | Has: as MP.2a | Has: "unit devices" (minimal), on fingers, strips and plates: a member drawn as units of another size than the others' falls short | Has: Monte Carlo |
| MP.3 | "As close as possible to each other" | Has: groups | Has: adjacent places, rows and frames | Has: "distance" (minimal, within 20 µm) and "compactness" (precise), tolerances of Ledare's own, as MP.3 states none, on fingers, strips and plates | Has: gradients, on transistors' fingers |
| MP.4 | "Preferably surrounded by one row of identical dummy devices" | Has: groups | Has: `row(..., dummies=n)`. Resistors and capacitors: real schematic dummies only (layout_coverage.md, "Dummy resistors") | Has: "dummies" (moderate): a gate beside every finger; an identical strip beside each long side of every strip, and an identical plate beside each side of every plate, as near as the group's widest gap between its own, a reach of Ledare's own, as MP.4 states none | Has in part: their stress after layout, on gf180mcuD by Ledare's rough estimate from SKY130's coefficients, as MP.5. Their etch: No, lithography, which nothing gives a basis to model (estimates.md, "What it leaves out") |
| MP.5 | "Identical surrounding around it", as an n-well beside one and a tap beside the other | Has: groups | Has: rows and frames; the same metal by `same_metal`, which the lowering's solve holds, none over a group's gates or each member's share alike (commit 3bfb2c465, commit 74cea75a0) | Has: "same diffusion lengths" and "same metal" (moderate), "same well edges" (precise), to tolerances of Ledare's own. Strips and plates: "same metal", over them; a channel's diffusion lengths and well edges don't apply to them | Has in part: the diffusion's stress after layout, read from each finger's SA and SB, which the extraction writes: sky130A's by its own models, and gf180mcuD's, which its models leave out, by Ledare's rough estimate from SKY130's coefficients (proposals/done/diffusion_stress.md). Well proximity: No, nothing confirmed to base a number on (estimates.md) |
| MP.6 | "Metal connection width and lengths to each identical node of the matched pair shall be similar" | Has: groups from moderate up (`EqualWiring`); `ParasiticSymmetry` and a group's drops | Has: pictures reflect wiring | Has: the matching test's "same wiring" (moderate, G10), each member's wiring to each net that the members share, its drawn widths' and lengths' resistance per unit, within 10 % of the largest's, a tolerance of Ledare's own; and the symmetry test's mirrored parasitics, drops and coupling, where declared, what the wiring does; both of transistors, resistors and capacitors, to tolerances of Ledare's own (`left_out`) | Has: the extraction. Its variation: No, local variation, as the legend's: estimates.md's one basis for wire mismatch is each PDK's global spread (its decision 10) |
| MP.7 | "Shall run in parallel and not in perpendicular or anti Parallel" | Has: groups | Has: one gate direction in the rows; and the current direction as a placement choice, the rows turning a group's places, where it asks for it, among the ways that share diffusion as often, so that each member has the same fraction of its fingers with its source on the left (decisions/rows.md; G11). A plain mirrored pair of an odd number of fingers a side can't be turned to meet it, as the mirror turns each of the image's fingers: an even number each, the schematic's | Has: "gate direction" (minimal) and "current direction" (moderate), tolerances of Ledare's own, on fingers and strips, a strip's by its heads and its terminal a. Plates: neither applies, as a plate carries no current along it | No: lithography, the source and drain's asymmetry, as the legend's |
| MP.8 | "Use cross-coupled or interleave kind of layout" | Has: groups | Has: the native rows' orders (ABBA, ABAB, quads) | Has: "interdigitation" (moderate) and "common centroid" (precise), tolerances of Ledare's own, on fingers, strips and plates | Has: gradients |
| MP.9 | "Do not use smallest design rule lines and widths", L and W "2 or 3X" the least | Has: groups from moderate up (`NonMinimumSize`) | Has: the schematic's sizes | Has: "non-minimum size", twice the least (decision 20), on fingers, strips and plates, each class's least the descriptor's; a strip's W held too where its class has one width | Has in part: Monte Carlo's area scaling. The edges' variation beyond it: No, lithography, as the legend's |
| MP.10 | No unrelated conductors, "metal, poly or salicided diffusion", over or under them | Has: groups at precise | Has: `clear` rows, and `same_metal(..., coverage="none")`, as 5.4 item 3's; no row draws another net's poly or diffusion over or under a device, and what crosses a strip or a plate, or stands under a plate, is the block's placement and pictures, which the matching test holds, though the lowering keeps no via's pads off a matched strip (proposals/framework_feedback.md, "The lowering keeps no via's pads off a matched strip") | Has: "no unrelated conductors" (precise, G4), other nets' metal, poly and diffusion over or under the gates, strips and plates at most 1 % of their area, a tolerance of Ledare's own (`left_out`) | Has in part: the extraction's coupling. Stress and passivation: No, nothing read gives a model of them |
| MP.11 | "Shall not be separated by unrelated devices in between" | Has: groups | Has: rows and frames | Has: "compactness" (precise), a tolerance of Ledare's own: another device's finger, strip or plate in a group's array falls short, of transistors, resistors or capacitors | Has: gradients |
| MP.12 | "Identical DC bias at all identical device nodes" | Has: groups that ask for drops | Has: the schematic | Has: the symmetry test's same drops, at the typical DC state, of groups of transistors, resistors and capacitors, to a tenth of their units' random spread, a tolerance of Ledare's own (`left_out`) | Has: the spec's DC states |
| MP.13 | "Same well (either both Nwell or both Pwell) underneath" | Has: groups, at every preset (`SameWell`) | Has in part: one polarity per group; a PMOS group's rows in one frame, which share its n-well; the resistors' strips in none, as passives.py draws no well under them. Rows in frames apart: No, nothing joins frames' wells, which the author's placement decides, and the check catches frames placed apart | Has: "same well" (minimal), every finger's channel and strip's body of every member in one connected n-well, the n-well shapes that overlap or touch, or every one in none, none across an edge, on every PDK. Plates: doesn't apply, a MIM's plates being metal, with no well of their own. A p-well isolated in a deep n-well, which Ledare doesn't draw, isn't told from the substrate | Has: the models' bodies, as drawn |

#### 13: dummy fill, the rows that apply

| Rule | What it asks | Intent | Technique | Check | Outcome |
|---|---|---|---|---|---|
| 13, the exclusion of fill | NDMY "to exclude dummy COMP generation in any area if needed", and PMNDMY for dummy poly2 and dummy metal likewise (drm_13.rst); the tables' first rows: NDMY "in certain critical High frequency/RF circuit areas" (DCF), PMNDMY "in Certain critical analog/RF areas" (DPF, DM) | Has: as DE.1, the block's statement of its critical areas | Has: as 7.7 note 2 | Has: as DE.1 | Has: as 7.7 note 2 |
| DCF.8b, DCF.11b | "There must be at least one row of dummy COMP (or substrate tie) between RES_MK layer and the transistor channel active if RES_MK layer's both side (x and y) dimensions are greater than" 80 µm, and NDMY likewise; both "For DRC" | All | Has: a tap row of the substrate's net between the marker and the channel, which a block states, `tap("vss")`, and `Layout.finish` holds every channel within DCF.1a's 20 µm of a marker larger than 80 µm both ways to, as the package reads the rule, naming the tap row to state where none crosses between them; the resistors draw RES_MK over their bodies and the MIMs NDMY (G26; intervening_rows.py) | Has: the package's own deck checks each channel within DCF.1a's 20 µm fill reach of such a marker for a row between them, which may have DCF.2a's 3 µm gaps | No: dummy COMP's effect on devices, as the legend's, of the row between the marker and the channel |

#### 14: reliability

| Rule | What it asks | Intent | Technique | Check | Outcome |
|---|---|---|---|---|---|
| 14.1.1 | A design range of −40 to 125 °C; below 0 °C, hot carriers per R-QR-MI-008 | Has: the use's lifetime (`ledare.Lifetime`) and the spec's conditions | Has: sizes | Has: the electromigration check fails a use hotter than its columns. Below 0 °C: No, R-QR-MI-008 isn't published (`aging`) | Has: simulation at the conditions' temperatures. Hot carriers: No, the models don't age |
| 14.1.2 | "Power supply voltage must satisfy both the hot carrier constraints on the drain voltage as well as the gate-oxide integrity constraints on the gate voltage", within 10 % over nominal (Vddmax), 3.3 V for LV and 5 V or 6 V for HV devices; "Similarly high voltage case drain and gate voltages shall not exceed more that 10%" | Has: the use's supplies (`ledare.Lifetime`) | Has: sizes and bias | Has: `voltages`, the use's highest supply against each class (`Voltages: supply`) | Has: the DC states and activities that `voltages` reads |
| 14.1.4.1, opening | "Power supply voltage must be controlled to within 10% over Vdd (Vddmax)", and "In case of multiple power supplies on same chip, special attention must be paid to FETs connected to higher power supply so that voltage across them does not exceed Vddmax for any significant amount of time" | Has: the use's supplies (`ledare.Lifetime`) | Has: sizes and bias | Has: `voltages` (`Voltages: gate and channel`, or `Voltages: transients` for a block-owned figure), every time point of the activities against each class's DC maximum (decision 7), the strictest reading of "any significant amount of time", or, where a block gives its own figure for a class's transients, a peak and a time past the maximum in a period that the check measures, with its reason | Has: the DC states and activities that `voltages` reads |
| 14.1.4.1 a | "Use minimum-channel FETs only when necessary" | All; a block declines or overrides Ledare's estimates, with why, where the least length is necessary | Has: L is a parameter | Has: `hot_carriers`, a device at its class's least length that the DC states or the activities give a current through its channel, 100 nA a square or more, at a \|V_DS\| above half of its class's most, each Ledare's rough estimate (G21; [Decisions](#decisions), 8), where estimates.md found nothing to base a lifetime on | No: aging, as the legend's |
| 14.1.4.1 b | Longer than minimum channel FETs "For applications where stability of linear region drive current or Tran conductance of an NMOSFET is critical and the very same NMOSFET is subjected to high drain-to-source voltage" | Has: `AgingCritical`, the block's statement ([intents.md](../../intents.md#aging-critical-devices); G21) | Has: as a | Has: `hot_carriers`, a stated device at the least length held as a, a finding of its own (G21; [verification.md](../../internal/decisions/verification.md#the-hot-carrier-check)) | No: as a |
| 14.1.4.1 c | Review circuits with high capacitive load, fan out, slow input ramp and high duty cycles "for voltages over Vddmax"; "In the event of high fanout (>10), speed-critical circuits should preferably be partitioned" | Has: `SpeedCritical`, the block's statement of its speed-critical nets, the guideline's own condition (intents.md, "Speed-critical nets"; G12) | Has: sizes and topology | Has: `voltages` (`Voltages: gate and channel`, or `Voltages: transients` for a block-owned figure) holds every time of the activities to the DC maximum (decision 7), or to a block's own figure for a class's transients, with its reason. Fanout above 10: `speed_critical_fanout`, each net that a block states speed-critical against 14.1.4.1 c's 10, its fanout the devices whose gates it drives, each device once, however many its fingers or its multiplier, its placed blocks' through their ports (G12) | No: as a |
| 14.1.4.1 d | "Minimize switching time and current in the circuits" | Has: the spec's power limits | Has: sizes | Has: the spec's power limit, which every block's spec states (decisions.md, "What a use requires of a block is data, ..."); its energy, where the spec states a limit | Has: the spec's energy and power measurements |
| 14.1.4.1 e | "Longer than minimum channel length should be used in circuits where NMOSFETs are used in bi-directional mode" | All: every NMOS in bi-directional mode, which the DC states' and the activities' currents show | Has: as a | Has: `hot_carriers`, an NMOS at its class's least length that conducts each way, from its drain to its source and back, at a \|V_DS\| above half of its class's most, Ledare's rough estimates (G21), so that a node kicked past a rail, which reverses a current at a few tens of mV, doesn't make it bidirectional | No: as a |
| 14.1.4.2, DC | The gate-node voltage at most 3.63 V, 6.5 or 6 V for thick gates | All | Has: sizes and bias | Has: `voltages`, \|V_GS\|, \|V_GD\| and \|V_GB\| (`Voltages: gate and channel`) | Has: the DC states and activities |
| 14.1.4.2, duty cycle | Excursions above the DC maximum allowed at a duty cycle that "will depend upon TDDB lifetime" | All | Has: as DC | No: held at the DC maximum instead, the strictest reading, which an estimate of the duty cycle would loosen (estimates.md, "An estimate loosens no figure that Ledare holds"); a block may hold a class's transients to its own figure, a peak and a duty cycle that `voltages` measures (`Voltages: transients`), with its reason, the block's judgment, not the duty cycle that TDDB lifetime sets | No: aging, as the legend's |
| 14.2 | Electromigration: Tables 14.3 and 14.4, at 85, 110 and 125 °C | All | Has: `width` and via arrays | Has: `electromigration`, the descriptor's columns | Has: the pool's currents |
| 14.3 | "If circuit situations are such that it expects certain device source/drain junctions to be forward biased under any circuit operation situations then those diffusions must be marked by the “Latchup_MK” layer with zero overlap to that diffusion and follow the I/O latchup rules" (14.3); 14.3.2's examples include "(b) Nodes that experience significant over voltage with respect to Vdd or under voltage with respect to Vss" | Has: the block's statement of the junctions that its circuit may forward-bias, `ForwardBiased(device, terminal, why)` (G7) | Has: Latchup_MK over each stated junction's run of diffusion at zero overlap (IO.0 b); a guard ring of its region's taps around its row, `ring(...)` (IO.1 a1, IO.3 a1; G6), in a second ring of the other region's taps, an n-well annulus around NMOS rows, `ring(tap(...), *ring(...), tap(...), name=...)` (IO.1 a2, IO.3 a2), which the rows draw 2 µm wide (IO.2, IO.4), both of which `Layout.finish` requires; and the other polarity's diffusion near it within IO.1 b's and IO.3 b's tap distance, which `finish` holds and the block's tap rows meet (G7) | Has: `well_bias` keeps every body on an extreme supply; `voltages` (`Voltages: junctions`) holds each MOSFET junction's forward bias to Ledare's estimate on gf180mcuD (estimates.md's step 4, commit 180a69aa2), a junction past it that the block doesn't state falling short, and a stated one that no condition puts past it, stale (G7); `Layout.finish` a stated junction's two rings, the second's width, contacts and space, and the tap distance near it (IO.1 to IO.4, G7) | Has: the activities' junction voltages, which `voltages` reads |
| LU.3 | Psub tap to NCOMP outside n-wells: 15, 30 or 50 µm by the space y to an n-well | All | Has: tap rows, which the rows keep within it (`Tech.tap_distance`) | Has: `tap_distance` | No: latch-up, as the legend's |
| LU.4 | N-well tap to PCOMP in the n-well, by y as LU.3 | All | Has: as LU.3 | Has: `tap_distance` | No: as LU.3 |
| 14.3.3 | "Diode under dc forward bias should be avoided as a circuit component"; if used, marked by Latchup_MK and "surrounded by N+/Nwell guard rings and optionally by P+ guard rings. Such rules need to be followed if significant over voltage and under voltage conditions exist in any diffusion in the core" | Has: as 14.3, of a MOSFET's junction. A diode under DC forward bias: `diode_bias` holds every diode of a block reverse-biased (G15), so that none is a circuit component under forward bias | Has: as 14.3, of a MOSFET's junction: the N+/Nwell ring around an NMOS junction its second ring, and its P+ ring the first. Around a diode: No, as `diode_bias` refuses a forward-biased one (G15) | Has: as 14.3; a diode, `diode_bias` (G15) | Has: as 14.3 |
| 14.3.4 item 3 | "Use butted source and substrate contacts as much as possible", else the least distance between source and tap | Has: as LU.8 | Has: as LU.8 | Has: as LU.8; and `source_tap_distance`, each of a block's own sources off its body, which no tap can butt, no further from the nearest tap of its region than the rows stack a tap row beside its row, which a block declines with its reason | No: latch-up, as the legend's |
| 14.3.4 item 4 | "Maximize the number of contacts and metal width in all guard rings" | All | Has: a guard ring's sides hold as many contacts as fit, its metal closed around its rows (`ring(...)`, G6); tap rows' contacts, as LU.7 | Has: `guard_rings`, each side's contacts against as many as fit in it, the ring's metal closed around its rows, and each side's metal against the room that the finished cell leaves beside it for a strip of m1's least width, which a block widens (`rail_width`) or declines | No: as item 3 |
| 14.3.4 item 5 | "Widen the widths of guard rings if found emptier space after the complete block layout" | All | Has: a guard ring's rows of contacts, which a block states on its taps (`tap(..., contact_rows=n)`), widening it | Has: `guard_rings`, a side beside which the finished cell leaves room for another row of contacts, which the block widens or declines | No: as item 3 |

#### Sections that don't apply, and the chip's

Of the sections not above, these hold rules or guidelines that the deck
doesn't check, beyond drm_16's rows, among them the 13 rules that the
pinned deck marks "is not a DRC check" and drm_16 doesn't list:

| Rules | What they ask | Answer |
|---|---|---|
| 4.1 note 11 | "Metal resistor should draw Metal1_Res to Metal5_Res for LVS purpose" | Doesn't apply: no metal resistor class; the descriptor's one resistor class is `poly_high` |
| 6.0 items 1 to 3 | Tapeout checklist: hierarchical GDS, every layer given, DRC passed | The chip's: the submission. A block's GDS is a cell per module, and DRC is its own check |
| 7.3 Note.1 | "Recommended Min. width to achieve stable LVPWELL resistor", 2 µm | Doesn't apply: no resistor class of LVPWELL, which Ledare draws as an N+ diode's p-well alone (G15) |
| NW.6_MV | NW.6, "Nwell resistors can only exist outside DNWELL" (7.4), of 5 and 6 V devices; the deck: "Rule NW.6_MV is not a DRC check", and it codes NW.6 (`nwell.rb`) | Doesn't apply: no resistor class of n-well, no DNWELL, no 5 V device |
| PL.12_LV | PL.12, "V5_Xtor enclose 5V Comp" (7.7), of 3.3 V devices; the deck: "Rule PL.12_LV is not a DRC check", and it codes PL.12 (`poly2.rb`) | Doesn't apply: a rule of V5_Xtor around 5 V COMP, which a 3.3 V device doesn't draw, and the descriptor has no 5 V device |
| 9.0, 9.1, 9.2, 9.3, 9.4 | Bond pads: 9.0's "The bond pad pitch and size should be increased whenever possible", 9.1's wire-bond rules, none of which the deck codes (PAD.4 among them), circuit under pad (whose CUP.4 and CUP.7 are drm_16's), bumping guidelines | The chip's: pads |
| O.PL.5a, O.PL.5b, O.SB.5a, O.SB.12 | 10.10's other rules at 0, starred: "Rules allowed minimum overlap and spacing are 0, so DRC deck will not check those rules"; O.SB.12 is the rule whose text drm_16 gives as O.SB.13 | Doesn't apply: no OTP_MK |
| MDN.10, MDN.13, MDN.16, MDP.13, MDP.14 | 10.12's rules that the deck marks "not a DRC check": MDN.10, MDN.13 and MDP.13 are headings whose sub-rules it codes (MDN.10a to MDN.10f, ...), and MDN.16 and MDP.14 say that "Others unlisted layer ... shall follow MV rules listed in section 7.0" | Doesn't apply: no LDMOS class |
| Y.DF.4d, Y.PL.6 | 10.13's rules inside YMTP_MK that the deck marks "not a DRC check" | Doesn't apply: no YMTP_MK |
| 10.4.2's notes | Option B "only supports 4 or more metal layers process", and options A and B "can not be used in the same process" | Doesn't apply: they ask nothing of a block's layout; the option is the PDK variant's, gf180mcuD's B (G.MIMTM's row) |
| 10.14 | The Schottky diode: "Multi finger devices should be used for lower forward series resistance", anode and cathode filled with contacts, their metal "maximized" | Doesn't apply: no Schottky diode class |
| 12 | Scribe line and the seal ring's guard ring, with 12.4's notes that the deck doesn't check staggered vias or rows of contacts (GR.9, GR.10) | The chip's: the seal ring |
| 13 | Dummy fill's other guidelines, among them DCF.9, "Just a guideline for RF circuits" | The chip's: the fill beyond the blocks, each of which carries its own, the PDK's scripts' (G30) |
| 14.1.3 | Burn-in at 150 °C and 1.1 VDD | The chip's: a test of the packaged chip |
| LU.1, LU.2 | Tap distances inside DNWELL, and of LVPWELL | Doesn't apply: no DNWELL |
| LU.5 | A NAT layer ringed by a PCOMP guard ring | Doesn't apply: no NAT |
| IO.0, IO.1, IO.2, IO.3, IO.4 | I/O latch-up: Latchup_MK on a pad's diffusion, its guard rings and their contacts | The chip's: I/O latch-up. A block's own forward-biased diffusion is 14.3's row |
| 14.3.4, opening | "As much spacing and guard rings shall be put as possible depending upon space availability", of "High voltage circuits", which "are highly sensitive for latch-up" | Doesn't apply: of high-voltage circuits, as items 1 and 2; every block's guard rings are items 4 and 5's rows |
| 14.3.4 items 1 and 2 | HV NMOS and PMOS far apart, double guard rings between HV and LV devices | Doesn't apply: no Dualgate, so no block draws a 5 or 6 V device |
| 14.4, 14.5 | ESD layout guidelines (G.LVESD, G.HVNESD, G.HVPESD, ...) and characterisation | The chip's: ESD |
| 14.6.1 item 2 | "Slots for metal lines wider than 30µm should be placed parallel to the direction of current flow"; item 1, slots in metal wider than 30 µm, is MSLOT.1, which the deck codes on each metal (MSLOT1.1 to MSLOT6.1) | Doesn't apply: no slot mark layers; metal wider than 30 µm fails MSLOT.1 |
| 14.6.2 items 1 to 3 | No active circuitry within 400 µm of a die's corner, 45° turns of metal and slots there, metal 300 µm from it | The chip's: die corners |

Read without rows, as the deck codes their rules, or as their uncoded
rules are drm_16's rows: sections 1 to 4, but for 4.1's note 11; 7's
rule tables, and 7.12's note 1, 7.14's notes 1 and 2 and 7.15's note,
which define coded rules; 10.1 and 10.2 (PRES.8 and LRES.8 are
drm_16's); 10.4.1, option A (MIM.12 and G.MIM are drm_16's); 10.5, 10.7,
10.9 and 10.11; 10.6.3's sample layouts, which MP.8 answers; 11, SRAM;
and 15, the device list. And, as their rules are of a device or a mark
that the descriptor doesn't have, though the deck codes none of them and
no source says so ([A row](#a-row)): 10.14's SK.1 to SK.17 and 10.15's
EE.\* rules, whose starred rows mark an LDMOS's figures, not uncoded
rules.

### SKY130

The periphery rules' flags count, over periphery-rules.rst: NC 20, RC 5,
RR 8, A 8. Of the RC and RR rules, errors.csv, "many of the automated DRC
rules that are checked by SkyWater" (errors.rst), has every one but
m1.pd.1 to m4.pd.1: SkyWater's own deck checks them, and whether the
open decks that Ledare runs do is [Decisions](#decisions), 3's. Rules
flagged CU (61) or IR (19) are for copper back ends; sky130A's is
aluminium (`AL`), so they are no rows, but for m1.11, which is NC too.
The other flags make no rows either, as each says how a rule is checked,
not that it isn't: LVS, "Rule handled by LVS" (x.11, metal fuses, which
the descriptor doesn't have either); NE, DE and TC, a rule not checked
for an esd_nwell_tap, a drain-extended device's source, or a cell named
"\*_tech_CD_top\*", none of which a block draws; F, "Rule intended for
Frame only", the chip's; P, AL, DNF and EXEMPT.

#### NC: not checked by DRC, a guideline only

| Rule | What it asks | Intent | Technique | Check | Outcome |
|---|---|---|---|---|---|
| x.4 | "Electrical DR cover layout guidelines for electromigration" | All | Has: `width` and via arrays | Has: `electromigration`, the standard cells' tech LEF's limits at 90 °C, SkyWater giving none (sky130A.txtpb), and Ledare's estimates above 90 °C and of licon (estimates.md's step 5, commit 9e5cdc518); poly's: `poly_currents`, against Ledare's rough estimate from GF180MCU's PL.10, 1 mA per µm (`estimated_poly_currents`, G2) | Has: the pool's currents |
| licon.12 | "Max SD width without licon": 5.7 µm | All | Has: a column of contacts in every source and drain region | Has: `contact_coverage` | Has: as DMF.4, at sky130A's rsh of 1.0 Ω a square (nfet_01v8): the squares that the extraction writes, which SkyWater's extraction rules ask for (rcx, SR.diff.2) by equations that aren't in the pinned sources, count the spreading along a stretch of the gate without a licon, Ledare's estimate in BSIM4's geometry forms |
| li.2 | "Max ratio of length to width of LI without licon or mcon": 10 | All | Has: the rows' and the lowering's li | Has: `contact_coverage` | Has: the extraction's li resistance |

The NC rules that don't apply:

| Rule | What it asks | Answer |
|---|---|---|
| x.7 | "Mask layer line and space checks must be done on all layers (checked with s.x rules)" | The chip's: the foundry's checks of the mask data |
| x.8 | "Use of areaid "core" layer ("coreid") must be approved by technology" | Doesn't apply: the descriptor's layout has no areaid.ce (81:2), "areaid core" (layers, table C4b) |
| difftap.12 | "ESD_nwell_tap is considered shorted to the abutting diff" | Doesn't apply: no esd_nwell_tap |
| m1.11 | "Max width of metal1after slotting", flagged CU | Doesn't apply: a copper back end's |
| mf.17 | "Offset between fuse_shields center and fuse center" | Doesn't apply: no metal fuse |
| hvdifftap.25 | "Min space of N+ Hdiff inside HVI across non-abutting P+_tap" | Doesn't apply: no `hvi` in the descriptor's layout, which defines "thick oxide for high voltage devices", so no block draws a 5 V device |
| denmos.9a, denmos.9b, depmos.9a, depmos.9b | Bevels of drain-extended devices | Doesn't apply: no drain-extended class |
| hv.X.6 | "Nwell biased at voltages >= 7.2V must be tagged with text 'shv_nwell'" | Doesn't apply: no `hvi`, so no block draws a 5 V device, whose well could reach 7.2 V; the core devices' ranges end at 1.95 V |
| vhvi.vhv.1, vhvi.vhv.2, vhvi.vhv.3, vhvi.vhv.4, vhvi.vhv.6 | Terminals at 12 V (16 V most) tagged by vhvi | Doesn't apply: no vhvi |
| pwres.1 | "Pwell resistor has to be enclosed by the res layer" | Doesn't apply: no p-well resistor class |

#### RC: recommended at the chip level, required at the IP level

| Rule | What it asks | Intent | Technique | Check | Outcome |
|---|---|---|---|---|---|
| x.22 | "No floating interconnects (poly, li1, met1-met5) or capm allowed" | All | Has: every shape has a net | Has: `Layout.finish` rejects a conductor that reaches nothing (decisions/verification.md, "No conductor floats: ...") | No: cause unstated, as the legend's |

| Rule | What it asks | Answer |
|---|---|---|
| m1.X.1, m2.X.1, m3.X.1, m4.X.1 (rendered "m1.-" to "m4.-") | Errors where a 700 × 700 µm window's metal density falls short under waffle drops; "Exclude cells whose area is below 40Kum2" | The chip's: windows of 700 µm under waffle drops, which every block's box carries over its own fill (G30). By its own words it excludes every block: the largest, the DAC comparator, is 10,212.5 µm² on gf180mcuD (commit 5e67809eb) and 4,727 µm² on sky130A (its golden's bounding box, 76.12 × 62.1 µm) |

#### RR: recommended at any IP level

| Rule | What it asks | Intent | Technique | Check | Outcome |
|---|---|---|---|---|---|
| x.18 | "Use redundant mcon, via, via2, via3 and via4" | All | Has: the tap strips hold as many cuts as fit, and the lowering's arrays and second cuts, as GF180MCU's DMF.3a | Has: `redundant_cuts`, as GF180MCU's DMF.3a. The package guideline deck checks this entry in part; remaining cases have separate index answers | Has: the electromigration check per cut; opens: No, yield |
| m2.3c | "Min spacing between floating_met2 with AR_met2_A >= 0.05 and AR_met2_B =< 0.032, outside areaid:sc", 0.145 µm | All | Has: every shape has a net | Has: the package guideline deck checks Table C3's floating_met2 predicates and 0.145 µm spacing; met2NotConnVia, which Table C3 doesn't define, by the package's reading | No: cause unstated, as the legend's. Its terms are net area ratios, a net's via2 area against its met2's area and perimeter (Table C3), which resemble an antenna rule's, but the source doesn't say what the rule guards against |

| Rule | What it asks | Answer |
|---|---|---|
| x.23f | "areaid:SubstrateCut (areaid.st, local_sub) must not straddle p+ tap" | Doesn't apply: no areaid.st in the descriptor's layout |
| x.27 | "If the sealring is present, then partnum is required" | The chip's: the seal ring |
| m1.pd.1, m2.pd.1, m3.pd.1, m4.pd.1 | Minimum metal pattern density | The chip's: density in 700 µm windows, which neither deck as run checks (`left_out`) |

#### A, notes and the other sources

| Rule | What it asks | Intent | Technique | Check | Outcome |
|---|---|---|---|---|---|
| hvnwell, its note | "All nwell connected to voltages greater than 1.8V must be enclosed by hvi" (periphery-rules.rst, the function line of the `(hvnwell.-)` table) | All | No, by decision: no block uses a 5 V device; pdks_and_tools.md adds `hvi` to the descriptor's layout with the first one ("A PDK's high-voltage wells' rule is ..."), and until then `high_voltage_wells` fails any well above 1.8 V rather than letting one through undrawn | Has: `high_voltage_wells`, at the nominal supply | Has: the DC states and activities' well voltages |
| Device details, operating ranges | Each device's "Operating Voltages where SPICE models are valid" (nfet_01v8) or "Operating ranges where SPICE models are valid" (res_high): nfet_01v8's V_DS and V_GS 0 to 1.95 V, V_BS +0.3 to −1.95 V; cap_mim 0 to 5.0 V; res_high_po 0 to 5.0 V | All | Has: sizes and bias | Has: `voltages`, as `MODEL_VALIDITY` (decisions 3 and 11), in `Voltages: supply`, `Voltages: gate and channel`, `Voltages: junctions` and `Voltages: passives`. \|V_GB\|, which the ranges don't give: Has, against Ledare's estimate (estimates.md's step 3, commit e63b4af53) | Has: the DC states and activities |
| res_high_po, current | "Currents up to 500 µA/µm of width" | All | Has: width and strips | Has: `resistor_currents`, DC | Has: the pool's DC currents |
| res_high_po, preferred use | "(preferred use ≤ 100 µA/µm)" | All | Has: width and strips | Has: `preferred_resistor_currents`, DC | Has: as above |
| res_high_po, fixed widths | "The fixed-width resistors may only be used in the above configurations" | All | Has: `poly_high` is res_high_po_0p35 at its fixed 0.35 µm (`fixed_width_nm`) | Has: LVS: Magic extracts a strip as res_high_po_0p35 only between 0.34 and 0.36 µm wide (sky130A.tech), and another width as another device | Has: its model |
| rcx.rst | "Routing and placement of devices over or under Precision resistors (xhrpoly_X_X) should be avoided": the periphery rules' rpm.1b to rpm.1f name res_high_po's five widths so | All: every res_high_po, sky130A's only resistor class, matched or not | Has: a block's placement and pictures choose what crosses a res_high_po or stands under it, which the check holds | Has: `routing_over_resistors` (G4), no area of any `poly_high` strip's body, matched or not, under or over another net's conductor, the guideline's "should be avoided" read strictly, with no figure. The DRC package's guideline deck reads the page's xhrpoly, under urpm, which Ledare doesn't draw (PRECISION_ROUTING) | No, by decision (decisions/verification.md, "Another net's conductor over or under a resistor's body ..."): G4 keeps every other net's conductor off and from under each body, so the coupling beside it is what is left, which neither extraction models (the page: "not included in layout RCX"; Magic's tech file removes resistor types "from all parasitic capacitance calculations", sky130A.tech, lines 5259 to 5262), and for which no sky130A block's spec shows a need. A basis exists if one is wanted: Magic's poly overlap and fringe figures, and the res_high_po_0p35 model's split of the body's capacitance half to each terminal (sky130_fd_pr__res_high_po_0p35.model.spice, lines 57 and 58), the split that Magic's comment is unsure of (lines 5261 and 5262) |
| TCONOVLP | "Minimum mcon overlap onto LI for reproducible contact resistance", 0.12 µm (the criteria page, Table 4, assumptions/04-physical.csv, line 45) | Has: groups, matched devices' mcons, as decision 15 reads GF180MCU's CO.6iii ([Decisions](#decisions), 10), and those of each device that carries a net that a block states resistance-critical (`ResistanceCritical`; G9). Others: No, as CO.6iii's other nets | Has: the rows and the resistors draw li 0.12 µm past those devices' mcons (`Tech.matched_enclosure`; G22). Others: as the intent | Has: `matched_cuts`, on those mcons, sky130A's answer its figure, a guideline, which a block declines with its reason (`no_matched_enclosures`; G22). Others: as the intent. No deck of the package codes it | No: as CO.6iii |
| POLYRCD, POLYRSPC | "Poly resistor width and spacing to reduce CD variation (um)", 0.33 and 0.48 µm (04-physical.csv, lines 60 and 61), read as of res_high_po (below) | All: every res_high_po | Has: the width, as res_high_po's widths are rpm.1b to rpm.1f's, 0.35 µm and up; the spacing, as the resistors draw strips 0.48 µm apart, poly.9's figure (sky130A.txtpb) | Has: the width, by Magic's DRC, which holds every res_high_po strip to 0.35 µm at least ("P+ poly.1a", sky130A.tech), and by LVS, as res_high_po's fixed widths; the spacing, by the package's own poly.9, 0.48 µm from a resistor's poly to all poly, its neighbouring strips' too | The width: Has in part: sky130A's Monte Carlo varies a res_high_po strip's sheet resistance by body_pelgrom/sqrt(w l) (`res_match`, sky130_fd_pr__res_high_po.model.spice), so that a wider strip spreads less, as 5.4 item 4 counts. The rest of a strip's CD, and the spacing: No: lithography, a strip's CD by its neighbours, as the legend's |
| MiM_AR | "MiM Capacitor aspect ration", 20 (07-other.csv, line 35), the figure that capm.6, "Maximum Aspect Ratio (Length/Width)", leaves N/A | All | Has: a capacitor's width and length are a block's parameters | Has: the package's own capm.6, a top plate's aspect ratio at most MiM_AR's 20 either way, the figure that capm.6 leaves N/A | No: cause unstated, as the legend's |
| known_issues | "Latchup and soft design rules", among the files for Mentor Calibre that the first publication lacks, of which "manually created files which provide similar functionality are available from SkyWater directly under NDA" (known_issues.rst, lines 48 to 57): SkyWater publishes no latch-up rules | All | Has: tap rows, as for the tap distance | Has: `well_bias` and `tap_contacts` against Ledare's estimates, GF180MCU's LU.9, LU.10 and LU.7 (estimates.md's step 3, commit e63b4af53) | No: latch-up, as the legend's |

| Rule | What it asks | Answer |
|---|---|---|
| m1.pd.2a to m4.pd.2b (8 rows, A) | How the density rules' windows are stepped | The chip's: density |
| hv.X.3 | High-voltage poly over diffusions that are all reverse-biased by 300 mV, "existence of reverse-bias is not checked by the CAD flow" | Doesn't apply: no `hvi`, so no high-voltage poly; and the high-voltage rules "apply for an operating voltage range of 5.5 - 12V" (periphery-rules.rst, the `(hv.-.-)` note) |
| hvnwell.11 | Nwell on a "Power_Net_Hv" net enclosed by hvi: "The rule will be checked in the latchup run" | Doesn't apply: it names the nets of a latch-up run's GUI, which Ledare doesn't run; what it holds, a well on a high-voltage net under hvi, the hvnwell note's row holds |
| hvnwell, its lv_net note | LV nets in an hvi well "should be tagged 'lv_net'" | Doesn't apply: no `hvi` |
| device details, generic resistors | "Generic resistors are supported in the PDK but are not recommended for analog applications" | Doesn't apply: no class of them |
| device details, NPN and PNP | "Using this device must be done in conjunction with the correct guard rings"; the NPN "must be used in the forward-active mode" | Doesn't apply: no BJT class |
| device details, cap_vpp | "The capacitors are fixed-size elements and must be used as-is" | Doesn't apply: no class of them |
| device details, cap_var | "There is no equivalent varactor for 5V operation. The NHV or PHV devices should be connected as capacitors for use at 5V" | Doesn't apply: no varactor class, no 5 V device |
| device details, nfet_03v3_nvt | "the minimum gate length for 3V operation is 0.5 µm" | Doesn't apply: no native device class |
| hv.rst | The high-voltage devices' gate and junction stress limits, "points of failure", ring devices for hv p-channel FETs, 0.5 µm channels, hv poly, and the very-high-voltage rules | Doesn't apply: no `hvi`, so no block draws a 5 V or higher device |
| areaid.ld | "Low tap density": "Should be used sparingly ... This layer is not to be used if a tapping solution can be found" (layers, table C4b) | Doesn't apply: the descriptor's layout has no areaid.ld; the rows keep the tap distance |
| areaid.sf, areaid.sl (81:7), areaid.sr | Signal pads' diffusions, wells and metal, "for latchup DRC checks" (gds_layers.csv) | The chip's: pads and I/O latch-up |
| areaid.hl | "HV nwell. Identifies nwells with thin oxide devices connected to high voltage" | Doesn't apply: no high-voltage nets |

SkyWater's antenna rules (antenna.rst) are checked by the DRC
package's own Table Ig section. A diode's reverse bias is `diode_bias`'s
(G15).

Two readings that the rows rest on:

- **POLYRCD and POLYRSPC** name a "Poly resistor", where the criteria
  page names a "Precision resistor" two lines below them, for a width
  "to accommodate 6 contacts across" (PRECRESW). The index reads poly
  resistor as including res_high_po: SkyWater's device details head it
  "P+ poly precision resistors" and call it "the poly resistor" ("A
  generic version of the poly resistor is also available",
  device-details/res_high/index.rst, line 61), and res_xhigh's page
  calls res_high_po "the P+ poly resistors"; PRECRESW sets a width for
  another purpose and sets no class apart. The narrower reading, the
  generic N+ poly resistor alone (res_generic_po), which the descriptor
  doesn't have, would ask nothing of the strips that sky130A draws, which
  poly.9's 0.48 µm holds besides.
- **sky130A's `matched_cuts` answer was wrong in its premise.** It was
  unchecked because "SkyWater's periphery rules recommend no enclosure of
  a contact or a via beyond the rules that DRC checks" (sky130A.txtpb).
  That is true of the periphery rules, but the criteria page asks 0.12 µm
  of li over mcon "for reproducible contact resistance" (TCONOVLP),
  SkyWater's counterpart of CO.6iii, and every sky130A layout drew 0.
  Step 1 changed no answer; G22 changed the reason with the answer, as
  [Decisions](#decisions), 10 decided: TCONOVLP's figure, a guideline that
  the rows draw and a block declines (`no_matched_enclosures`).

Read without rows, with why: the criteria page beyond the rows above,
whose tables are process data (thicknesses, implant angles, junction
depths) and the least dimensions that the rules derive from, or figures
that a rule holds (XMAXCON's 5.7 µm is licon.12's); layers.rst with
gds_layers.csv and its tables, which define the layers that rules use
(Table C3 defines m2.3c's terms), but for the areaid rows above;
summary.rst; errors.rst and errors.csv, a list of rules that SkyWater's
deck checks, with metblk.\* and chipint.\* among them, which the periphery
rules don't have ([Decisions](#decisions), 3); masks.rst and masks.csv;
wlcsp.rst, the chip's; background.rst; rcx's tables, extraction's figures,
but for rcx.rst's guideline; hv's tables, of devices that the descriptor
doesn't have; and device-details.rst, an index.

### What the inventory comes to

A row is a rule ID or a numbered item, as the index would hold it: a
table row above that names several (DCF.2a to DCF.10, IO.0 to IO.4,
SKY130's m1.pd.2a to m4.pd.2b) counts each, and a section of the chip's,
as 12, counts once. Held by the block's fill are the rules of the dummy
fill's pattern that each block's own fill, the PDK's scripts', holds by
construction (DCF.2a, DCF.3, DCF.10, DPF.2a, DPF.3, DPF.10, DM.2a, DM.9
and DM.10; G30), which were the chip's, and which fill_pattern_test holds
of the scripts' fill on fixtures of Ledare's own.

| | Rows | Four parts | Sections, by their rows | Don't apply | The chip's | Held by the block's fill |
|---|---|---|---|---|---|---|
| GF180MCU, drm_16 | 54 | 14 | 3 | 15 | 13 | 9 |
| GF180MCU, section 5 | 36 | 34 | 0 | 1 | 1 | 0 |
| GF180MCU, sections 4 and 6 to 14 | 85 | 40 | 0 | 24 | 21 | 0 |
| SKY130 | 66 | 17 | 0 | 28 | 21 | 0 |
| All | 241 | 105 | 3 | 68 | 56 | 9 |

Of the 105 rows answered in four parts, by part, each ID counted as
above (the tables' 102 rows, of which DMF.3a and DMF.3b, DCF.8b and
DCF.11b, and POLYRCD and POLYRSPC each name two, as the index's groups
expand them), a part that is "Has" for some of what the rule holds and
"G*n*", "No" or "Not yet" for the rest, as 5.3 item 6's check and MP.6's
outcome, counted as Has:

| Part | All | Has | Not possible | Not yet |
|---|---|---|---|---|
| Intent | 65 | 40 | 0 | 0 |
| Technique | | 103 | 2 | 0 |
| Check | | 104 | 1 | 0 |
| Outcome | | 60 | 45 | 0 |

Of the intents, 65 are All: no block states anything, and 40 rest on a
block's statement, matched groups' above all.

The outcome's 45 "not possible" say that no simulation of Ledare's
measures what following the rule buys: 44 for want of a model and of any
basis for one, mostly the legend's latch-up, yield, lithography, plasma
damage and aging, the local variation of five rules' cuts, and three rules
whose sources state no cause; and rcx.rst's by decision, though a basis
exists. They don't say that Ledare can't follow the rule, as DMF.6's
technique and check are Has. Every one of them but one has a check, which
holds what simulation can't show: the duty cycle of a gate's excursions,
held at the DC maximum, the strictest reading, which a search can't
exploit. DMF.1's 45° corners have a check, the package guideline deck's of
a bus's square turns, and lack the technique, as Ledare draws rectangles
alone. hvnwell's note lacks it by decision, as no block uses a 5 V device,
and its check fails any well above 1.8 V. 14.1.4.1 a, b and e, longer
channels than the least where hot carriers would age a device, were the
rows that a search could exploit with nothing in Ledare to catch it, by
taking the least channel wherever it buys speed or area; G21 gives them
rough figures of Ledare's ([Decisions](#decisions), 8), and holds them to
those figures (`hot_carriers`), b of the devices that a block states
aging-critical.

The 45 understate what no simulation measures: 20 outcomes counted as
Has, MP.4's, MP.5's and DE.1's among them, are "No" for part of what
their rule buys, as DMF.3a's opens, LU.9's latch-up and DE.1's Ioff.

G30 answered the outcome's last 3 "not yet", 7.7 note 2, 13's
exclusion of fill and DE.1's coupling, with each block's own fill in its
extraction and its specs. MP.4's and MP.5's stress on gf180mcuD,
which its models leave out, is Ledare's rough estimate, SKY130's
coefficients on each finger's SA and SB after layout, a proposal of its
own as estimates.md's decision 10 decides of a reader that Ledare lacks
([diffusion_stress.md](diffusion_stress.md)). It built each
finger's SA and SB in the netlists after layout, which sky130A's own
models read, and nrs and nrd that count how much of a source's or a
drain's width its contacts span, which answered DMF.4, DFM.10's rest and
licon.12.

## Later steps

The gaps that the inventory showed, each a step that the user chose,
with the rows that it answers; each is built. A step that moved a
drawing measured its cost first, as commit 5e67809eb did. A step that brought a
figure of Ledare's names its basis, and its report and sign-off line
call the figure Ledare's
([Where a PDK gives no figure](#where-a-pdk-gives-no-figure)).

| Step | What it builds | Kind | Rows it answers |
|---|---|---|---|
| G1 | A check of the space between gates on one diffusion, PL.3b's 0.26 µm for 3.3 V devices, on by default in the Guidelines part (decision 5). The package's guideline deck checks straight and compound COMP polygons where the gate gap crosses COMP. The rows draw 0.52 µm today | Check built | PL.3b |
| G2 | Poly in the electromigration check's network, at PL.10's 1 mA/µm, or a check of its own beside the resistor currents; with it, the runs of poly that carry a DC current below a width of Ledare's, twice the least, after MP.9's "2 or 3X" (another rule's figure of the same PDK), unless the step measures a better one. Built as checks of their own, `poly_currents` and the guideline `narrow_poly`, with poly meshed in the electromigration check's network code (decisions/verification.md, "The poly checks"); a run is held where its DC drop is 1 mV or more, a rule of thumb of Ledare's, and SKY130 by Ledare's rough estimates from GF180MCU's rules; no better width was found to measure | Check built | PL.10; 5.3 item 4 |
| G3 | Butted taps: a technique of the rows, a source region butted to its body's tap, with a statement that a block makes and a check of it, Ledare's, as the check reads the statement (drc_package.md's decision 4, as revised on 2026-11-04). Built (commit 461b1c714): `row(..., butted=True)`, a tap of the other implant butted against each outer end of a row's diffusion that is a source on its bulk, by the descriptor's butting figures (GF180MCU's NP.4a, CO.5a, NP.6 and DF.11; SKY130's poly.6, licon.5b and difftap.4), its row next to no row of its implant or butted row; `Layout.finish` holding the rows' butted taps to their statements; and `butted_taps`, a guideline on gf180mcuD, unchecked on sky130A, each of a block's own devices at a row's outer end whose source is on its body, wherever the rows can butt a tap, turning it to put its source there, against a tap butted there. Measured first, block by block on gf180mcuD: the Miller OTA's load and driver now butt their taps, at no area at the block's sizes (its size variants of twice the driver's fingers and length 1.00 and 0.83 µm wider); 21 layouts decline the rest, each device with its block's reason, what butting cost where it drew, the area (the current mirror's 8.7 %, the low-offset OTA's loads' 7.2 %, the power switch's 2.1 %, the Miller OTA's second stage's 1.5 %) or a matched group's rule (the double tail's latch left its switches a finger each at a diffusion's end, and the preamplifier's load put the outputs' m3 over 2.19 % of the quad's gates, against 1 %), or what stands in the way (a neighbouring row of the same implant, a picture's shared columns, or, for the OTA's load, its picture at one more finger) | Intent, technique, check built | LU.8; 14.3.4 item 3 |
| G4 | Unrelated conductors over and under matched devices, beyond the other nets' metal over a group's gates, strips and plates that the matching test's no unrelated metal holds (G5): poly and salicided diffusion over or under any group's units; every conductor under them, such as other nets' metal below a capacitor's bottom plates; and every other net's conductor over or under a res_high_po body, matched or not, which rcx.rst asks and neither extraction models. Built (commit adf1cf9da) as the matching test's "no unrelated conductors", which "no unrelated metal" became, every conductor over or under a precise group's units at most 1 % of their area, and a sign-off check, `routing_over_resistors`, no area of a strip's body of a class that the PDK names under or over another net's conductor, sky130A's poly_high by rcx.rst, a guideline (decisions/verification.md, "A precise group asks for no unrelated conductors, ..." and "The routing over resistors"); no block's layout falls short of what they add, the poly, diffusion and conductors under a group's units and the routing over res_high_po: the groups that list no unrelated conductors, the SKY130 StrongARM's input pair and the folded cascode's three precise groups, listed no unrelated metal before, for other nets' metal over their gates | Check built (the matching test's, by its intents; rcx.rst's, on every res_high_po) | MP.10; 5.4 item 3; rcx.rst |
| G5 | The matching test's rules for resistor and capacitor groups, which it named "not checked": built, measuring them by their strips and plates, but for MP.6's and MP.12's drops and coupling, the symmetry test's, which G29 takes | Check built | MP.1 to MP.13 for passives; G.MIMTM for passives; 10.6's notes and 10.6.1's capacitor and resistor pairs |
| G6 | Guard rings: a block's statement of the devices that a ring surrounds, a primitive of the rows that draws rings of taps around them, and a check of them. Built (commit df2d59f06): `ring(tap(...), *rows, tap(...), name=...)`, the block's statement of the rows that a ring surrounds, its two tap rows joined at their ends by columns of taps, closed in diffusion and metal, of the substrate's p+ around NMOS rows or a well's n+ around PMOS rows, which routes cross on a layer above its metal; and `Layout.finish`'s check that a stated ring's tap is closed around its rows and of their region's type (decisions/rows.md, "A block states a guard ring around rows, ..."; verification.md, "A guard ring's tap is closed ..."). Measured first, the rows ringed and the cell drawn from its picture: the low-offset OTA, whose README asks for a ring around each quad, 1.8 % larger on sky130A (3762 against 3694 µm²), every check and the spec after layout passing, which rings them there, and 6.9 % on gf180mcuD (1098 against 1027 µm²), where its picture's `vdd` landings at the load's ends meet the rings' corners and two matched vias fall short of their enclosure, which a redrawn picture would need, so not there; the StrongARM's pair and tail, 7.4 % larger on gf180mcuD (317.6 against 295.7 µm²) and 7.5 % on sky130A (190.7 against 177.4 µm²), whose sources ask for no ring. The OTA's pair and the current mirror have a tap row on one side alone, which a ring would need a second tap row and a line of the picture for; no other block's sources ask for isolation, so none rings. sky130A: SkyWater's rules name guard rings only for its BJTs, which the descriptor doesn't have, and its latch-up rules are under NDA; the rings draw and `finish` holds them there. And `guard_rings`, a guideline on gf180mcuD, unchecked on sky130A: a stated ring's sides each hold as many contacts as fit, its metal closed (14.3.4 item 4), and no side has room beside it in the finished cell for another row of contacts (item 5); a row without a ring is no finding, as DFM.9 ranks a ring best and avoids only a single tap, which the rows' tap rows never draw (verification.md, "A stated guard ring holds as many contacts as fit ...") | Intent, technique, check | DFM.9; 14.3; 14.3.3; 14.3.4 items 4 and 5 |
| G7 | Forward-biased diffusions: a block's statement of the diffusions that its circuit may forward-bias; Latchup_MK, which the layout draws on them, with G6's rings around them; and a check that compares the statement with the junctions that the voltage check's simulations forward-bias, at estimates.md's forward-bias estimate on gf180mcuD, which the voltage check holds since its step 4 (commit 180a69aa2). The layout draws by the statement, never by a simulation. Built (commit 0d628a31f): `ForwardBiased(device, terminal, why)`, a schematic intent, the block's statement of a MOSFET's junction with its body that its circuit may forward-bias; Latchup_MK in gf180mcuD's descriptor (`LayoutRules.latchup_mark`, 137/5), which `Layout.finish` draws over each stated junction's run of diffusion at zero overlap (IO.0 b), refusing a stated device whose row stands in no guard ring of its region's taps (IO.1 a1, IO.3 a1; decisions/rows.md, "A stated forward-biased junction's diffusion is marked ..."); and in the voltage check, on a PDK that marks such a diffusion, a stated junction past its forward-bias figure is the block's; a stated one that no condition puts past it, a statement of which the bench gives no evidence, falls short unless known_violations lists it with the evidence that the bench lacks; and an unstated one past it fails whatever known_violations lists, saying how to state it, as a decline of the estimate is refused, a block's own figure setting where its junctions conduct (decisions/verification.md, "A block's statements of its forward-biased junctions ..."). Measured first: no block's simulations forward-biased a junction past Ledare's estimate on gf180mcuD, so no block stated one; the buck stage (blocks/buck_stage), added as a specimen, states MN's drain, which its switch node pulls below vss in each dead time, marked and in its second ring on gf180mcuD; on sky130A the inverter's `y` and inverter_x3's `mid` overshoot into their PMOS's forward bias, past the models' valid range, which a statement doesn't lift. sky130A has no marker layer and its latch-up rules are under NDA: the rings still go around a stated row, and its voltage figures stay as they hold. Built (commit 113d7a6ad), G7's second part, which 14.3 and 14.3.3 ask of a forward-biased diffusion in the core as of a pad's: a ring around a ring, `ring(tap(...), *ring(...), tap(...), name=...)`, a ring of the other region's taps around a ring of its own (`Taps.around`), an annulus of n-well around a substrate ring (IO.1 a2, IO.3 a2), which the rows draw at least the descriptor's width (`LayoutRules.second_ring`, 2 um on gf180mcuD), as many rows of contacts in it as fit, a tap of a width (`tap(..., width=...)`; IO.2, IO.4); `Layout.finish` requiring a stated junction's ring to stand in one where the descriptor gives the figures, and holding the finished cell to them: each side's width, the contacts over 5 % of the tap's area, the space from the marked diffusion at most 15 um, each row that holds a stated device held so, and, on the assembled cell, its children's among it, the other polarity's diffusion near a marked run at most 2 or 5 um from its region's taps' contacts at its furthest point, as LU.4's tap distance is measured (IO.1 b, IO.3 b; decisions/verification.md, "A stated junction's second ring ..."); and `well_bias` the second ring's net, a supply port's or a ground port's, through its parents (IO.1 a2, IO.3 a2). Where the deck allows no hole in an n-well but over a deep n-well (`LayoutRules.nwell_hole_rule`, sky130A's nwell.6), the rows refuse an n-well's ring around a substrate ring, naming the rule; sky130A gives no I/O figures, so `finish` asks no second ring there (decisions/rows.md, "A ring may surround one ring of the other region's taps, ..."). Measured first, ring_cases' fixture, rows unrouted: on gf180mcuD the single ring's 12.1 um^2 (NMOS) and 13.8 um^2 (PMOS) become 68.4 um^2 with a second ring 2 um wide; on sky130A the PMOS's 7.5 um^2 13.4 um^2 with one of one row of contacts. ring_cases' double rings pass DRC and LVS, both on gf180mcuD, the PMOS's on sky130A, and the substrate inside gf180mcuD's annulus extracts as Magic's one substrate node | Intent, technique, check | 14.3; 14.3.3; IO.1 to IO.4 |
| G8 | Built by commit 725557e22, after this inventory was first read: every connection held to two cuts, the lowering placing a second where it finds room, single cuts only on the nets, or at the vias (commit d360b33d6), that a block states, with why, each Not OK in its sign-off table; framework_feedback.md's entry on the 7 single via1s beside matched first vias, "A filled cut's metal stops where the track ends", went with it | Technique, check | 7.12 note 2; 7.14 note 3; DMF.3a; DMF.3b; 5.3 item 8; x.18 |
| G9 | As [Decisions](#decisions), 4 decided: the matched figure beyond a matched device's contacts and first via1s; and, of matched devices' contacts too, a rule of the matching test comparing where a matched group's members' contacts stand in their sources and drains, the rest of DFM.10 beside G20's widest stretch. Built, measured first: `ResistanceCritical(net)`, an intent by which a block states a net whose cuts' variation matters, every transistor with its source or drain and every resistor with an end on it drawn and held as a matched device, which no block states, as the candidates gain little (decisions/schematics.md, "A block states its resistance-critical nets, ..."); Via2 to Via4 on matched nets declined, as their figure no longer drew 7 of 30 gf180mcuD layouts and grew the double tail by 15.6 % (decisions/verification.md, "A matched device's vias above its first via1s keep ..."); and the matching test's same contact positions in every preset, within 10 nm, which every group of both PDKs meets (decisions/verification.md, "Every matched group asks for the same contact positions, ...") | Intent, technique, check built | CO.6iii; Vn.3iii; Vn.4iii; 5.3 item 3; DFM.10 |
| G10 | A rule of the matching test comparing the widths and lengths of a matched group's wires to each identical node. Built (commit adf1cf9da) as "same wiring", from moderate up (`EqualWiring`): each member's wiring to each net that the members share, its units' drawn metal's, cuts' and poly's resistance to the net's pins, or to its other devices' terminals on a net without one, in parallel per unit, within 10 % of the largest's, a tolerance of Ledare's own: today's blocks' wiring alike measures up to 8.46 % and their wiring unalike falls short from 11.2 %, but two unalike feeds on sky130A pass, at 8.75 % and 9.84 % (decisions/verification.md, "A matched group from moderate up asks for the same wiring, ..."); the CDAC, the current DAC, the current mirror, the folded cascode, the mirror bank, the gf180mcuD OTA and the low-offset OTA list what falls short | Check built | MP.6 |
| G11 | Current direction as a placement choice of the rows. Built (commit 397651402): where a matched group asks for the same current direction and its members' fractions of fingers with their source on the left differ, planning turns the rows that hold them another way that shares diffusion as often as drawn, both halves and the axis, or keeps them where every such way shares less, the check showing the shortfall (decisions/rows.md, "Where a matched group asks for the same current direction, ..."). Measured first over every block's groups on both PDKs: the groups that fall short, the StrongARM's latches and the double tail's NMOS latch, are mirrored pairs of a finger a side, which no turning meets, so no layout changed; every other group that asks met it already, by its even fingers, its shared diffusion or its mirror. sky130A: its rules ask nothing of a matched pair's current direction; the matching test holds it there as on every PDK, and the rows turn for it alike | Technique built | MP.7 |
| G12 | A block's statement of its speed-critical nets, and a check of their fanout above 10, 14.1.4.1 c's figure, the fanout being the devices whose gates a net drives, a device of several fingers or a multiplier counting once, as a logic gate's input does. Built (commit 43466e726): `SpeedCritical(net)`, an intent, module content, which validation holds to a signal net of the module, stated where a block's own documents say that its use needs the net's edges fast (the StrongARM's and the double tail's clocks); and `speed_critical_fanout`, a guideline of the sign-off checks, each stated net's devices, its placed blocks' through their ports, against gf180mcuD's 10 from its sign-off file and, on sky130A, which gives none, Ledare's rough estimate of it, GF180MCU's figure; a block that states no net has its line OK, "No net stated speed-critical" | Intent, check built | 14.1.4.1 c |
| G13 | Relaxed width, space, enclosure and end cap where Ledare's measure finds room, on by default. Ledare reads the PDK's 5.3 item 2 range of 10 % to 20 % at its lower end, rounded to the grid, for 5.3's items and derives its own figures for DFM.2, DMF.6, DFM.7, DFM.8 and DFM.11. For DFM.11, G13 supplies Ledare's farther-apart spacing figure; the package guideline deck checks relative spacing across the coded gate topologies. A block may state an opt-out technique with a reason; the check counts its findings and the Guidelines line rates Not OK, naming "Accepts ... (count): <why>" as G8 does, and covered findings do not fail the block. A decline remains Not OK with its reason. Built: least-width metal lines widened by the figure where room allows, a DFM.2 pair by the largest grid step that fits, with the check of the finished cell, whose finding that the width pass's recorded outcome explains is Not OK with that reason, and one that nothing covers or explains fails; and DMF.5's end pads, a cut at the end of a line at most twice its width padded by its PDK enclosure on each side, a finding on a generated landing Not OK with the blocker that G13 recorded at its cut (no room, a pad left out to keep a mirrored pair alike, or a neighbouring pad that wants the same room), which doesn't fail, and one with no recorded blocker failing, as Ledare's reading and the deck's differ; and the same-net notch fill, which fills with the net's metal the notch that a pad would leave beside more of its net where the fill keeps the rules, and draws the pad, or records why not (commit f0b855bce); and 5.3 item 3's enclosures, a cut's metal grown past its least enclosure by 10 % where room allows, not over a pin of its net, and DMF.6's end caps, a gate's poly lengthened past its diffusion from PL.4's least by 10 % where room allows, the other implant's space from its poly kept, each with a statement to keep the least (`least_enclosures`, `least_end_caps`) and the check of the finished cell, whose finding that the pass's recorded outcome explains is Not OK with that reason (commit 9a10b3c40). And the relaxed spaces of 5.3 item 2 and DFM.2: the layout draws two nets' metal at Ledare's relaxed space, 10 % above the least, by default, as it draws, the cell growing where it must, and the rows their poly to COMP (DFM.7, DFM.8) and a step's wider gate (DFM.11) likewise, the PDK's least kept for legality; a block states `least_spaces` where the solve can't make room, a via's second cut that fits only at the least stands there, and the check of the finished cell finds every pair nearer than the relaxed space, which a statement or a second cut must explain or the block fails (commit 1e852d1c2). 5.3 item 6's run length: No, by decision; the extracted coupling holds what the rule is for. The decisions are in decisions/layout_library.md | Technique built; check built | 5.3 items 1 to 3; 5.3 item 6; DFM.2; DMF.5; DMF.6; DFM.7; DFM.8; DFM.11 |
| G14 | The package's guideline deck checks the pictured shape selectors and DMF.5 end pads. DMF.1 checks neighbouring square bus turns on two or more lines, with facing legs and no same-layer metal between them, including each U or Z corner. DFM.11 checks wider-region closer gate pairs in jogged arrays, on stepped COMP with Poly2 heads or steps on both edges, across separate COMPs, and at constant-width 45° jogs. The ledger names unpictured forms; SH.9 device and net context belongs to G27. | Check built | SH.3; SH.4; SH.6 to SH.9; DMF.1; DMF.5; DFM.11 |
| G15 | Antenna diodes: a diode class and its drawing (layout_coverage.md, "Diodes"), and a check that each diode is reverse-biased at the DC states and in the activities, as ANT.16 asks of a diode added for a ratio. Built, both parts (commit 70e853967, commit 6c8489d58): by commit 70e853967, on both PDKs the N+ diode in the substrate and the P+ diode in an n-well, the classes `ndiode` and `pdiode`, devices of the circuit with their models, and `Layout.diode`, which draws one with its marker and its tap: GF180MCU's N+ diode in LVPWELL, without which its KLayout LVS finds none, and SKY130's in a ring of tap, whose holes its KLayout LVS takes the anode from. Both LVS and the extraction see each as its class (foundry_lvs_test), and both decks credit it, which the conformance suite's repaired antenna fixture shows. And by commit 6c8489d58 the check, `diode_bias`, a rule on both PDKs, ANT.16's and SkyWater's AntennaDiode's, whose shortfall no block lists: each diode, at every level, reverse-biased at the DC states and over the activities' periods, from the electromigration check's pool, which holds its terminals already, its anode at most the forward bias that the voltage check allows its junction above its cathode, the core NMOS's of N+ in the substrate and the core PMOS's of P+ in an n-well: SkyWater's own 0.3 V and 0.1 V on sky130A, Ledare's rough estimate of the same on gf180mcuD, which a block may override with its own and not decline. No block has a diode yet | Technique, check built | 5.4 item 2; 8.0 notes; ANT.16's reverse bias; docs/rules/antenna.rst:EGAR condition line 54 |
| G16 | Fill exclusion where needed: built (commit 1196ce3b0), a block's statement of its fill-sensitive and critical areas, `Layout.exclude_fill(*members, why=...)`, its members resistors or capacitors, a block's areas its own to state, which a parent merges where DE.4 asks (G30), none derived by default; PMNDMY in gf180mcuD's layout; NDMY over every MIM's bottom plate, a unit's too, and NDMY and PMNDMY over each stated area, its members' bounding box as drawn; and `Layout.finish`'s check that NDMY covers the bottom plates and the stated areas and PMNDMY the stated areas, each alone (decisions/layout_library.md, "A block states where the foundry's fill is kept out, ..."). The package has no check of NDMY over a MIM's bottom plate: its own_rules.md found no rule that asks for one. On sky130A, whose rules ask for none, a stated area gets SkyWater's waffle-drop layers, Ledare's reading (G30) | Intent, technique, check | 7.7 note 2; DE.1; 13, the exclusion of fill |
| G17 | More tap contacts than LU.7's 3 %: `tap(..., contact_rows=n)`. Built (commit f310fc47b): a tap row of n rows of contacts, the tap as tall as holds them, at CO.2b's array space from 4 x 4 contacts, which gf180mcuD's descriptor now states, its neighbours' contacts the array's pitch away (decisions/rows.md, "A tap row draws as many rows of contacts as it states, ..."), and `tap_contacts` counting every row. Every gf180mcuD region of the blocks was above 3 %, the least 3.26 % (the Miller OTA's core well); on sky130A, against Ledare's rough estimate of LU.7, the mirror bank's substrate (2.94 %) and the low-offset OTA's well and substrate (2.16 % and 2.22 %), which listed their shortfalls, now draw two rows in two and four of their taps, at 4.40 %, 3.60 % and 3.70 %, their cells 0.02 and 0.16 µm taller | Technique built | LU.7 |
| G18 | MIM_L_MK on a MIM's length, for a foundry's LVS: built (commit 46375f378), on every top plate, 0.1 µm deep along its edge at the start of its length, across its width, as the PDK's MIM generators draw it; the package's own deck checks that each top plate has a whole edge on the marker, and a test that the PDK's KLayout LVS deck extracts the MIM as drawn with it and none without it (decisions/layout_library.md, "A MIM capacitor's top plate carries the PDK's length marker, ...") | Technique built | MIMTM.12; 4.4's truth table, the MIM's row |
| G19 | As [Decisions](#decisions), 8 decided of hot carriers: a check of a block's MOSFETs wired as capacitors, each with its drain and source on one net and its gate on another, their gate area together, the block's and its placed blocks', against Ledare's rough estimate on both PDKs, 10000 µm², from a gate oxide's defect density of 0.1 a cm² (Bearda's thesis, 2001) at a yield loss of 1e-5, Ledare's (`mos_capacitor_area`). The total, as devices in parallel cost the same yield; neither PDK bounds it: GF180MCU's MOS capacitors have a least size alone, DF.1c's 1 µm, its maximum COMP width (DF.2b) exempts capacitors that MOS_CAP_MK marks, which Ledare doesn't draw, and bounds a width alone, MIMTM.8b's single MIM and the MOSFETs' model bins (G27) bound one device, the antenna rules bound ratios that a larger gate eases, and 14.1.4.2 names TDDB lifetime without data that would scale it with area | Check built | 5.3 item 5 |
| G20 | gf180mcuD's contact coverage, an estimate of Ledare's in estimates.md's form, on the loading of a check's estimates that its step 3 built (commit e63b4af53): the widest stretch of a source or drain along its gate that no contact reaches, at a figure from CO.2a's contact space, DMF.4's own form, measured first against the rows ([Decisions](#decisions), 7). Built at 0.305 µm, what a centred column at CO.2a's space leaves past its end, CO.4's 0.07 µm and half of CO.1's and CO.2a's 0.47 µm: every source and drain of the 29 gf180mcuD layouts within 0.29 µm. DFM.10 in part: comparing where matched devices' contacts stand is G9's, built | Check built | DMF.4; DFM.10 |
| G21 | As [Decisions](#decisions), 8 decided: rough figures of Ledare's for 14.1.4.1's guidelines on hot carriers, held by the voltage check from its pool: a device at the least channel length that the activities give both a drain current and a \|V_DS\| above a fraction of its class's maximum (a); the same of the devices that a block states (b); and an NMOS at the least length whose drain current reverses (e). a and e built (commit a760c1a30) as a check of their own, `hot_carriers`, a guideline on both PDKs, reading the pool's DC states and, over the activities, each channel's static drain current from a pool of its own, at Ledare's rough estimates: a current through the channel of 100 nA a square or more, the constant-current threshold's (Ortiz-Conde et al., 2002), at a \|V_DS\| above half of the class's most, a rule of thumb, e's each way, as a node kicked past a rail reverses a current at 0.03 of the most or less; sky130A has no row, as SkyWater states no such guideline, and holds GF180MCU's by Ledare's estimates (decisions/verification.md, "A MOSFET at its class's least channel length that ..."). b built (commit d4ab10a8b) as `AgingCritical(device)`, the block's statement, which the same check holds as a ([schematics.md](../../internal/decisions/schematics.md#intents)) | Intent, check built | 14.1.4.1 a, b and e |
| G22 | sky130A's li over matched devices' mcons at TCONOVLP's 0.12 µm: `matched_cuts` on sky130A, its answer and its reason changed together ([Decisions](#decisions), 10), drawn by the rows as gf180mcuD's matched contacts are, its area measured first, as commit 5e67809eb's was. Built (commit 7ae90cf95): sky130A answers `matched_cuts` by TCONOVLP's figure, li over an mcon by 0.12 µm on every side, a guideline, as the user decided on 2026-11-06, though the DRC package's ledger reads its kind as a rule's; the rows and the resistors draw a matched device's li by it, a matched region between gates as long as its 0.41 µm strap and li's space need, an end region's contact as far from its gate, and an unmatched group's regions as before, the strap reaching over the edges of gates longer than 0.17 µm, its own net; the sign-off file names no deck's guideline for it, as none codes it; and a block declines it with a statement and its reason, `no_matched_enclosures`, which its parameters give for a variant on a PDK, its matched devices' cuts then drawn at li's own enclosure and the check's line Not OK, accepting them (decisions/verification.md, rows.md, pdks_and_tools.md). Measured first: all 7,891 matched mcons of 22 sky130A layouts stood flush with their li on a side, ct.4's 0, the voltage divider's 10 nm inside. Held so, none falls short; the resistor preamplifier 13.1 % larger, its quad's least-length regions, after a picture edit that lets the replica row widen between its tail columns, every other layout that draws it within +2.6 %, some smaller. The double tail and its authored construction decline it, as with it their decisions took 521 and 522 ps against 500 ps and 1.366 and 1.372 pJ against 1.33 pJ after layout, and the StrongARM's four tracks, whose threshold scan then found no threshold; their geometry is main's. Keeping the li off the gates measured up to 18.0 %, the StrongARM's, over its ceiling | Technique, check built | TCONOVLP |
| G23 | res_high_po's strips at POLYRSPC's 0.48 µm, a drawing change of every sky130A resistor, measured first, and a check of it | Technique, check built | POLYRCD, POLYRSPC |
| G24 | Table C3's floating_met2, AR_met2_A and AR_met2_B over a cell's nets, and m2.3c's 0.145 µm between what they select | Check built | m2.3c |
| G25 | A check of a MIM's aspect ratio, at most 20 | Check built | MiM_AR |
| G26 | DCF.8b and DCF.11b: the package checks channel active in DCF.1a's 20 µm fill reach for an intervening row with at most DCF.2a's 3 µm gaps. Technique built (commit 4dd79fb74): a tap row of the substrate's net between the marker and the channel, which a block states, and which `Layout.finish` holds every channel to, as the package's deck reads the rules, naming the tap row to state where none crosses between them (intervening_rows.py; decisions/rows.md). No gf180mcuD block draws a marker larger than 80 µm both ways, so no layout moved | Check built; technique built | DCF.8b; DCF.11b |
| G27 | What a device's class implies, from the circuit, which drc_package.md's decision 3 makes Ledare's: Ledare's extraction tested against SkyWater's extraction rules, a fixture a rule, each held or naming the reader that Ledare lacks (a proposal of its own, as estimates.md's decision 10 decides), the part built as extraction_rules_test (commit 132518327), whose fixtures hold 21 of the 24 rows, 9 of them since the extraction's copies of the tech files and the patches to Magic's source, and find that 3 don't apply (decisions/verification.md, "Ledare's extraction is tested against a PDK's extraction rules, ..."); Ledare's LVS against the recognition rules of the devices that it draws, built as fixtures of Ledare's own that the PDK's KLayout LVS deck and Ledare's LVS each run, a class that the GDS doesn't carry held from the circuit (commit b3a62ae11; decisions/verification.md, "The devices that Ledare draws are held to each PDK's rules of device recognition ..."), which answers by `lvs` every row that this row names but the rcx rules and rcx.rst's; and each device's W and L against its class's model bins and allowed sizes, the part built as the device sizes' check (commit f94f932eb), from the circuit, which holds a passive by the sizes that the PDK publishes, an area as an area, and by its generator where it publishes no figure (decisions/verification.md, "A device's sizes are held to what its class allows, ..."), which answers poly.X.1's other FET classes, res_high's allowed widths and rpm.1b, as no gf180mcuD row of G27's is of a device's W and L. SH.9 separate resistor heads and their nets belong here, and PRES.9a and HRES.12a's Poly2 body without RES_MK. G27's extraction follow-up fixes the extraction for the rcx rows that its fixtures don't hold, each fix flipping its fixture's pin. Its first part, the parasitic extraction's patched copies of the PDKs' Magic tech files (commit 80d19e22f; decisions/verification.md, "The parasitic extraction reads a copy of a PDK's Magic tech file, ..."), leaves the diffusion's resistance to the models, with each transistor's nrs and nrd from its geometry, and takes SKY130's contacts to the models' figures and GF180MCU's contact on poly to GF's, which holds SR.diff.2, CT.licon.1 and CT.licon.3, and GF180MCU's published figures but its n+ poly's and its n+ diffusion's. Its second part (commit e9245c46a), patches to Magic's source that add what the tech file has no syntax for, which the copy then gives: a wire's width bias, which holds SR.X (decisions/verification.md, "A wire's resistance a square is of its width as made, ..."); a fringe rule's least distance, which holds mos.2, li beyond it keeping its fringe; and a contact beside a head as part of it, with the head's poly a type of its own, which holds res.6 to res.8. SR.diff.1, whose words ask only that diffusion have no extracted resistance, is held by its diffusion's measure; a drain's contact column, 2.4 % over a ladder of Ledare's, which the rule says nothing of, as Magic's network divides the li over and between the contacts, is a characterization that pins what Magic extracts (commit 8f63ac98d; decisions/verification.md, "Ledare's extraction is tested against a PDK's extraction rules, ..."). GF180MCU's n+ poly sheet, 7.4 % over, its models' n+ diffusion, 7 ohms a square against GF's 6.3, and its capacitance documents' disagreement are upstream findings. Each row's measured figures are in extraction_rules_test.py's output and its data, ledare/layout/extraction_rules/sky130A.txtpb | Check built | SH.9; PRES.9a; HRES.12a; SKY130's rcx rules (23 records) and rcx.rst's manual capacitance; via2.X.1; antenna.rst's LVS convention. GF180MCU's truth table (4.4) for the devices that Ledare draws (3.3 V NMOS and PMOS, the n-well tap, P+ poly and 1K HRS) and for the 2K and 3K HRS, which only their class tells from the 1K; 10.3's Resistor layer |
| G28 | Guidelines that only a spec's stated limit holds: in the sign-off table's Guidelines part, a line per block for each, OK where its spec states a limit that holds it, and Unchecked where it states none, its result saying so. Unchecked, not Not OK, as the block could state one, which is what decisions/verification.md rates Unchecked ("Unchecked where the block leaves the line unchecked, as it could change"), and as the user decided that "unchecked should not result in a 'Not OK' rating". New, as no step rates a block's spec for a guideline: G13 draws, and the Guidelines part rates the decks' findings. Built: the guidelines in the PDK's sign-off file (`spec_held_guidelines`) (commit e96b4a7c0), 5.4 item 4 in a block with a resistor, held by a limit that states `holds=RESISTOR_SIZE`, on a spread of Monte Carlo samples that its resistors' mismatch gives what its use requires, and 5.3 item 7 in a block with a port of supply or ground, held by a limit after layout on a drop of its supply or ground that states `holds=SUPPLY_WIRING`, the spec's limits found by `holds=`, never by their labels (commit fc9fd4549) (decisions/verification.md, "A guideline of the PDK's that only a limit of the block's spec can hold ...") | Check built | 5.3 item 7; 5.4 item 4 |
| G29 | The symmetry test's same drops and same coupling for groups of resistors and of capacitors, which it named not compared: each member's terminals' drops at the typical DC state, held to a fraction of the members' own mismatch, as a transistor group's are to its unit's. Built: each member's share of its voltage that its wiring takes, and a capacitor's other plate's coupling per unit, to a tenth of two units' spread from a Monte Carlo of them (decisions/verification.md, "The symmetry test compares a group of resistors or capacitors ...") | Check built | MP.6 and MP.12 for passives |
| G30 | Each block's own fill, in its extraction and its specs. Built (commit 02f831ad3): the PDK's own generator fills each block's cell in an action after the layout's (ledare/layout/fill/fill.py): on gf180mcuD its KLayout scripts (libs.tech/klayout/tech/scripts/fill_all.rb, with `no_scribe_line`), which third_party/pdk patches to take their thread count as a number, to leave no unplaced fill cell and to keep out of the blockages below; on sky130A its Magic fill style, `wafflefill()` in sky130A-GDS.tech, which Ledare runs on the flattened block without tiles, its coarser passes kept from the metals beside, Ledare's choice. A ring inside the block's box keeps its fill as far from whatever stands beyond the box as the generator keeps its fill from anything that a block draws (4, 29.7 and 6 µm for gf180mcuD's dummy COMP, poly2 and metal, by DCF.6b, DPF.11 and DM.8; the style's own spaces on sky130A), so that a block needs nothing of its neighbours. Marks over the filled box keep a parent's fill and a chip's off it: on sky130A SkyWater's waffle drops on all seven layers (cfom 22:24, cp1m 33:24, cmm1 62:24, cmm2 105:52, cmm3 107:24, cmm4 112:4, cmm5 117:4), which x.15a's exception allows in the die; on gf180mcuD `Metal1_BLK` to `MetalT_BLK` and `PR_bndry`, and `COMP_BLK` 22:5 and `Poly2_BLK` 30:5, which the manual doesn't define and which a parent's or a chip's fill strips. Each PDK's Magic is patched to read the marks onto its fill-block plane. A parent fills its own area around its blocks, and routes over a block only on the layers that the block leaves open (`Layout.leave_open`), which `Layout.finish` holds. A block whose schematic declares mirror images gets fill mirrored across its axis, and across its middle row too where its picture is its own image top to bottom. Exclusions mark only a block's stated areas (G16), on sky130A the waffle drops, Ledare's reading, as no SkyWater rule asks for one; the block's own fill keeps out of them, so it meets DCF.11a and DPF.18, and a parent merges its blocks' areas where DE.4 asks. Extraction reads the fill as metal of its layer, each square a floating net with its capacitances, and takes each out of the netlist exactly, a charge-neutral conductor f leaving C_if·C_jf/ΣC_f between each two of its neighbours i and j; nothing is grounded. The post-layout specs, DRC, LVS and the symmetry, matching and electromigration tests read the filled layout, and the sign-off's Spec line names the fill. What the cdac's exclusion buys was measured once, and what the fill costs to extract and simulate (proposals/done/block_fill.md). Rejected there, each measured: leaving the chip's generator no room, by an exact check and a second pass off the generator's lattice; squares across the block's edge; pocket marks; SkyWater's `.be` blockages and `prBndry` (metblk.1, metblk.2, metblk.6); NDMY and PMNDMY over a whole block. It reverses proposals/done/signoff.md's "What is the chip's" for fill, which is now the block's; density stays the chip's to check. Its proposal: proposals/done/block_fill.md | Technique, outcome | 7.7 note 2; 13, the exclusion of fill; DE.1's coupling |

What no step here can build, as the rows say: an outcome where Ledare
has no model and no source read gives a basis for one (latch-up, aging,
yield, lithography, plasma damage, dummy COMP's effect on devices, a
cut's or a wire's local variation), or whose source states no cause,
which the rows' checks hold instead; what a decision leaves out, as
rcx.rst's outcome; a figure that would loosen what Ledare holds; and
what is the chip's. A
guideline without a figure isn't among them: a step gives it a figure of
Ledare's, said to be Ledare's
([Where a PDK gives no figure](#where-a-pdk-gives-no-figure)). Nor are
the readers that Ledare lacks, which are proposals of their own
(estimates.md, decision 10).

The last of the work closed with D9, D10 and D11's ledger data and index
exceptions; D3 and D4's formerly `not_yet` cases, their partial remainders
given to named owners; G13, with default relaxed rules and end pads; G27's
extraction follow-up (its row above), the parasitic extraction's patched
copies of the tech files and the patches to Magic's source, whose fixtures
hold every rcx row that applies; and G30, each block's own fill in its
extraction and its specs. Outcomes that needed models of their own came
with their own proposals: SA and SB, nrs and nrd by the contacts' span,
and gf180mcuD's stress by Ledare's estimate (diffusion_stress.md). D8's
upstream bug reports were deferred by the user's decision of 2026-11-04.
These outcomes have homes in the index, and the models' in estimates.md
too. The cuts' and wires' variation is "No", as no source gives a local
figure (estimates.md, decision 10), and the coupling beside a resistor's
body is left out by decision.

### The rows answered unchecked, sorted

drc_package.md's [The rows answered
unchecked](drc_package.md#the-rows-answered-unchecked) sorts the 149
sky130A and 189 gf180mcuD rows that the index answered unchecked on main
481b901e, and gives the geometric ones, the chip's, the exceptions and
what can't be checked. The rest are this proposal's: those that need what
a GDS doesn't carry, which now name a step here, and those that a check of
Ledare's holds already, which now name it.

Of the index's rows answered `unchecked`, six sky130A rows and 13
gf180mcuD rows give the reason why no check holds them, gf180mcuD's 5.3
item 6 among them, by decision. gf180mcuD's other 73 say what holds them
instead: 69 the PDK's fill scripts, which draw a block's fill ("Held by
construction"), 62 of them the fill's pattern, its spaces from what a
block draws and its exclusions, which fill_pattern_test holds on fixtures
of Ledare's own; two a block's statement or Ledare's drawing ("Held:");
one the resistors' own rules, which the deck checks; and one the rows'
drawing of a run's steps. Neither index has a `not_yet` answer left:
sky130A's went as G27's extraction follow-up was built, and gf180mcuD's
four as G13 was. Two of the rows below, DMF.4's and DFM.10's under the
ledger's prose keys, answered "Not yet" without a step as the inventory's
rows of the same rules did, until diffusion_stress.md built their reader.

**A step here**, 28 sky130A rows and 35 gf180mcuD rows, the sky130A rows
as the sort first read them on 481b901e, of which G27 has since answered
all 28 (below):

- **G27**, new, 28 and 6: sky130A's extraction rules,
  `docs/rules/rcx/resistance-rules.csv`'s records 2, 5 to 10, 12, 13, 17
  to 19 and 21 and `capacitance-rules.csv`'s 2, 5 to 7, 14, 17, 19 to 21
  and 25, and rcx.rst's manual capacitance (line 117); via2.X.1's
  connections (`p041-via2_dotdash.csv:2`); antenna.rst's LVS convention
  (line 32); poly.X.1's other FET classes (`p028-poly_dotdash.csv:2`);
  res_high's allowed width (`device-details/res_high/index.rst`, line 20);
  gf180mcuD's truth table (4.4) for the devices that Ledare draws, the 3.3
  V NMOS and PMOS, the P+ poly resistor, the 1K HRS and the n-well tap
  (`08_Topological_Truth_Table15.csv:6`, `:8`, `:47`, `:50`, `:77`), and
  10.3's Resistor layer (`drm_10_03.rst:4`). It is new because no step
  here reads Ledare's extraction or LVS against a PDK's rules, and a
  device's W and L by its class came here from the package with decision
  3; one step, as each rule reads what a device's class implies, from the
  circuit. The truth table's 2K and 3K HRS rows (`:52`, `:54`), which
  D11 first answered absent, name G27 too: their layers are the 1K's,
  and only the class, which the LVS deck takes from its POLY_RES option,
  tells them apart. G27's device sizes' check has since answered
  poly.X.1's other FET classes and res_high's allowed width, and its LVS
  part via2.X.1's connections, antenna.rst's convention and gf180mcuD's
  rows, the 2K and 3K HRS's too, as `lvs`, held by fixtures that the
  PDK's KLayout LVS deck and Ledare's LVS run (`foundry_lvs_test`);
  with them gf180mcuD's PRES.9a, HRES.12a and SH.9's separate heads,
  which named G27 as the package's cases; and its fixtures of Ledare's
  extraction sky130A's 24 rcx rows: 21 held (`has_check:
  "extraction"`) and 3 that don't apply.
- **Steps that the inventory had**, 29 gf180mcuD rows, most of them rules
  that the inventory answers in four parts already, under another of the
  ledger's keys (drm_16's, or a prose line's), whose rows now say the
  same: G2, 5.3 item 4 (2); G3, LU.8 and 14.3.4 item 3 (5); G4, 5.4 item 3
  (1); G5, G.MIMTM, 10.6's systematic mismatch and bigger L and W, and
  10.6.1's capacitor and resistor pairs (8); G6, DFM.9 and 14.3.4 items 4
  and 5 (5); G9, DFM.10's comparison of matched contacts (1); G13, 5.3
  item 6's long parallel runs (2), with G13's spaces and a Guidelines
  check of its own; G15, 5.4 item 2 and ANT.16's reverse bias (3), whose
  diodes G15 draws and whose bias its check holds; G16, DE.1 (2). G12's
  two rows, 14.1.4.1 c, moved when it was built: `speed_critical_fanout`
  holds them, below, and G21's last, 14.1.4.1 b, when its b was:
  `hot_carriers` holds it. G13's two, 5.3 item 6's long parallel runs,
  moved when its relaxed spaces were built: its case is answered
  `unchecked`, No, by decision, as Ledare checks no run's length, and its
  guidance in four parts. G18's two rows, MIMTM.12 and the truth table's
  MIM, which asks for MIM_L_MK, moved when it was built: the package's own
  deck holds MIMTM.12 in full, and the MIM's row is `drc`'s, below. So did
  G16's two, DE.1's, to `Layout.finish`, which holds the fill exclusions
  over the bottom plates and the stated areas alone, with three prose rows
  that PMNDMY in the descriptor made apply, 10.8's opening and section
  13's NDMY and PMNDMY lines (`drm_10_08.rst:4`, `drm_13.rst:8`, `:14`);
  DPF.18, DPF.19 and DM.8, then absent by their dummy layers, are held by
  each block's own fill since G30. G9's row, DFM.10's comparison of
  matched contacts, moved when it was built: `matching` holds it, by its
  same contact positions. G3's seven rows, LU.8 and 14.3.4 item 3, moved
  when it was built: `butted_taps` holds them. G15's three, 5.4 item 2 and
  ANT.16's reverse bias, moved when its check was built: `diode_bias`
  holds them, below. So did G6's nine, DFM.9's and 14.3.4 items 4 and 5's
  four-part rows, their prose rows and their ledger cases: `ring(...)`
  draws a guard ring, `Layout.finish` holds it closed and `guard_rings`
  its contacts and room; 14.3's and 14.3.3's rows, whose rings G6 draws,
  waited on G7 alone. Their intents and checks, and their two ledger
  cases, moved with G7's first part: `ForwardBiased` states a junction,
  the layout marks it and rings it, and `voltages` holds the statement;
  their techniques with G7's second part, the I/O rules' second ring and
  tap distances, which `Layout.finish` holds.

**Held already**, 10 sky130A rows and 54 gf180mcuD rows, each now naming
its check (`has_check`), or, for guidance, with its four parts:

- `voltages`: sky130A's hv.rst failure points of high-voltage devices
  (lines 16, 17, 25 and 26, and the requirements of lines 19, 28 and 34),
  as the voltage check holds the 5 V class at its models' ranges, 5.5 V
  across the gate and 11 V from drain to source, at or below the 7.3 and
  8.1 V at which the oxide fails and the 11 V of the junctions, as
  sky130A.txtpb says; gf180mcuD's supply and gate-oxide limits
  (`drm_14_1.rst:12`, `:14`, `:16`, `:33`, `:51`) and the duty cycle over
  the DC maximum (`:53`), which the check holds at the DC maximum, the
  strictest reading;
- `tap_distance`: LU.3 and LU.4's eight cases (`55_Latch-up_152.csv:10` to
  `:17`);
- `well_bias`: LU.9 and LU.10, 14.3.1's and drm_16's cases;
- `electromigration`: 14.2's lifetime (`drm_14_2.rst:4`), and its formula
  below 110 °C (`:35`), as the check takes the column at or above the
  junction temperature;
- `postlayout`: 14.1.4.1 d (`drm_14_1.rst:43`), as every block's spec
  bounds its power (decisions.md, "What a use requires of a block is data,
  ..."); and, as G28 built them, 5.3 item 7's top metal and 5.4 item 4's
  wider and longer resistors (`drm_05_3.rst:18`, `drm_05_4.rst:10`, each
  case and guidance), which only a limit that a block's spec states holds,
  and which the sign-off table's Guidelines part rates OK where it states
  one and Unchecked where it states none;
- `matching`: 5.4 item 5 (`drm_05_4.rst:12`) and 10.6's consultation of
  the designer (`drm_10_6.rst:67`), which the matched groups state; and,
  since G9, DFM.10's case (`drm_05_2.rst:74`), its same contact positions;
- `drc`: 5.3 item 10's labels and 5.4 item 1's resistor rules
  (`drm_05_3.rst:24`, `drm_05_4.rst:4`), the first's guidance too; and,
  since G18, the truth table's MIM
  (`08_Topological_Truth_Table15.csv:59`), whose FuseTop the PDK's
  MIMTM.7 holds to CAP_MK and the package's own MIMTM.12 to MIM_L_MK,
  the fuse marks that it bars being none that the descriptor draws;
- `antenna`: 8.0's two repairs (`drm_08.rst:15`, `:17`), which serve the
  antenna rules;
- `redundant_cuts`: 5.3 item 8 (`drm_05_3.rst:20`);
- `mos_capacitor_area`: 5.3 item 5 (`drm_05_3.rst:14`), whose gate areas
  G19 holds against a figure of Ledare's, the antenna ratios staying the
  deck's;
- `hot_carriers`: 14.1.4.1 a, b and e (`drm_14_1.rst:37`, `:39`,
  `:45`), against Ledare's rough estimates, which G21 built, b of the
  devices that a block states aging-critical;
- `diode_bias`: since G15, ANT.16's reverse bias and 5.4 item 2's case
  (`28_ANTENNA2_67.csv:2`, `drm_05_4.rst:6`), and sky130A's EGAR
  condition's (antenna.rst, line 54), each diode held reverse-biased;
- `speed_critical_fanout`: 14.1.4.1 c (`drm_14_1.rst:41`), each net that
  a block states speed-critical, its fanout above 10, which G12 holds;
- `contact_coverage`: sky130A's XMAXCON (assumptions.rst, line 79),
  licon.12's 5.7 µm; gf180mcuD's DMF.4 (`drm_05_2.rst:32`), against
  Ledare's estimate, which G20 built;
- `Layout.finish`: as Ledare draws rectangles alone, sky130A's x.2 of via3
  and via4 in areaid.mt (`p018-x_dotdash.csv:7`), as x.3's row, and
  gf180mcuD's SH.1 and SH.2 (`drm_05_1.rst:6`, `:13`); the pins within
  their drawing, gf180mcuD's label layers (`drm_04_1.rst:22`); a gap
  under a conductor's space on one net, sky130A's manual merge
  (summary.rst, line 14), whose other layers the decks' spaces hold;
- in four parts: gf180mcuD's guidance of LU.9 and LU.10 (drm_16's), 5.3
  item 5, 5.4 items 1 and 5, 10.6's consultation of the designer, and
  14.1.4.1's opening and a to e, as the inventory's rows of the same
  rules; and 10.6.1's NMOS and PMOS pairs, held by the groups and the
  matching test.

Three gf180mcuD rows are sections that other rows answer
(`no_requirement`): drm_16's 10.6.2, case and guidance, and 13.0. Outside
these rows, 10.6.1's NMOS and PMOS pairs' cases (`drm_10_6_1.rst:8`,
`:15`) named G5, the passives' step, and now name `matching`, as their
guidance; its BJT pairs' case (`:24`) named G5 too, and D11 answered it
absent because the descriptor has no BJT class.

### Beyond geometry, from the package

The user, on 2026-11-04, moved here what drc_package.md had taken beyond
geometry:

> For the rules and guidelines that go beyond geometry, I think we could
> add those things to pdk_rules.md instead, and keep drc_package.md to
> geometry-level DRC checks, and pdk_rules.md to checks that need tighter
> integration with Ledare.

So a rule that a GDS's geometry shows, the connectivity that a deck
rebuilds from it included, is the package's, and one that needs what the
GDS doesn't carry, a net's voltage, a device's class, a simulation, an
extraction or a block's statement, is a step here.

drc_package.md's decision 3, as revised on 2026-11-04, moves here what it
had given the package with per-net annotations: a space that depends on
the voltage between two nets, and a device's W and L against its class's
table. Of the ledger's rules of either kind, what Ledare draws today
reaches W and L alone, res_high's allowed widths and poly.X.1's other FET
classes, which G27's device sizes' check holds. The rules by voltage are
of layers and devices
that the index answers absent, and come back as rows here when Ledare
draws them, to be answered by a check that reads the nets' voltages from
the DC states and activities, as the voltage check does: on sky130A,
hv.X.3's reverse bias, the high-voltage rules' 5.5 to 12 V scope and
nwell's voltage tag (`periphery.csv`), and hvnwell.11's high-voltage nets,
which need `hvi`; on gf180mcuD, NAT.6's different potentials, MDN.10f's
interconnect over 6 V and DV.4's oxide by voltage, which need NAT, the
LDMOS marks or Dualgate. A space between the shapes of two nets, which the
GDS's connectivity shows, stays the package's, as D3's hvnwell.8.

## Steps

1. **The index and its test.** `rules.proto`; `gf180mcuD_rules.txtpb`
   and `sky130A_rules.txtpb`, every row of
   [The inventory](#the-inventory) as it is answered there;
   `rules_steps.txtpb`; each PDK's parser of its sources and its
   sweep's list, every line answered; the pinned manuals as Bazel
   repositories, as [Decisions](#decisions), 2 settles;
   `<pdk>_rules_test`; layout_coverage.md's cells naming the rules that
   their techniques serve; gf180mcuD_signoff.txtpb's comment above
   `left_out`'s `matching` entries replaced by a pointer to the index;
   the decisions' entries ([Decisions](#decisions), 5). It changed no
   check, no drawing and no figure, and no existing target depended on
   the new files or repositories. From then on the index is each row's
   record, and the inventory here its first reading.
2. **Later steps**, of [Later steps](#later-steps), as the user chose
   them, each a merge request that moved its rows from "not yet" to
   "has" in the index, in the same change, and measured first what it
   moved.

## Decisions

The user decided every one on 2026-11-02, by taking each
recommendation: "update the proposal's status to be decided, and mark
the recommended decisions for the 'Decisions' section as the decided
thing". Each keeps its options and facts, as the record of what was
weighed.

1. **Where the index lives.** Decided by the file structure that is
   more logical, as the user's guidance on 2026-10-31 has it, with
   reruns handled by extraction where they would weigh.
   *Decided:* a file per PDK of its own, `<pdk>_rules.txtpb`, its
   message in `rules.proto`, read by its test alone, with the steps in
   one file for both. The index is another kind of thing than a
   sign-off answer: rules by the PDK's IDs, from a list that the PDK
   owns, answered across all four parts, citing the descriptor's
   hazards as much as the sign-off file's, with sources, a parser and a
   sweep of its own; in the sign-off file it would be most of the file
   and stand beside half of what it cites
   ([Where the answers live](#where-the-answers-live)). An edit of a
   row reruns that test. *Alternatives:*
   - **the extraction form**: the index as `Signoff.rules` in the
     sign-off file, as the coordinator first suggested, which would keep
     a PDK's sign-off answers and its rules in one file, and whose
     compile writes the sign-off answers without the rules for their
     readers and the rules alone for the index's test, one extraction
     per PDK. An edit of a row would rerun the compile, whose answers'
     output stays byte-identical, the rules' output and the index's
     test, and nothing else; a change of the index's messages would
     rerun what a change of signoff.proto does, 261 actions, 0.29 h by
     Commit 333a32fbf's measure, once in step 1 and with each later change of them.
     Taking it revises decisions/pdks_and_tools.md, "A sign-off answer is
     in a file that only its readers load, as a report is, ...": its
     reasoning would become sources structured by what they hold, each
     reader's part extracted at build time;
   - the sign-off file without the extraction (an edit of a row would
     rerun every sign-off, matching, resistor current and high-voltage
     wells' report, 149 actions on gf180mcuD, as commit 333a32fbf measured an edit of
     gf180mcuD_signoff.txtpb before it compiled the file);
   - a markdown table with a test that parses it (decisions.md's
     protobuf entry).
2. **What the test reads.** *Decided:* the manuals, pinned as Bazel
   repositories, google/gf180mcu-pdk at a897aa30, the commit that the
   pinned PDK names, and google/skywater-pdk at 7198cf64, the commit
   read here; the pinned deck's comments; and the sweep's lines, each
   answered once in a stored list, failing on a line that the list
   doesn't hold ([The test](#the-test), 6). The sweep is the only part
   that catches a guideline in prose that an update adds, which check 3
   can't: it makes an update edit the index's pin, which proves no
   reading, and SKY130's pin never moves by itself. *Cost:* 364 lines
   answered once in step 1 (239 of GF180MCU, 125 of SKY130), and a
   reworded line fails until it is answered again. *Alternatives:* the
   manuals and the comments alone, with check 3 the only guard for
   prose; a list of IDs checked into the repository (what the index's
   author typed, so a missed rule stays missed).
3. **Step 1's scope.** *Decided:* as [A row](#a-row) draws it: the
   rules that a PDK's sources say aren't checked, the guidelines,
   recommendations and criteria that they give, and the uncoded rules
   that this reading met and that apply (DCF.8b and DCF.11b).
   *Alternative:* also a comparison of every rule of both manuals with
   the open decks' code. On GF180MCU it would list the rules that the
   deck doesn't code and no comment marks, which this reading met in
   part ([A row](#a-row)); on SKY130, the rules that SkyWater's own deck
   checks (errors.csv, which also holds metblk.\* and chipint.\*, rules
   that the periphery rules don't have) and that Magic's `drc(full)` or
   KLayout's `sky130A_mr.drc` may not, as SkyWater's own decks are
   Calibre's ("manually created files which provide similar
   functionality are available from SkyWater directly under NDA",
   known_issues). It would read both open decks' sources rule by rule,
   with no published list to start from; framework_feedback.md's
   "Nothing checks a PDK descriptor against its deck's rules" is its
   nearest entry.
4. **The matched figure beyond decision 15's scope.** signoff.md's
   decision 15 holds CO.6iii, Vn.3iii and Vn.4iii on matched devices,
   the rows drawing 0.12 µm there; commit 5e67809eb added their first via1s.
   GF180MCU's rules say "Minimum ... overlap ... for minimum contact
   resistance variation (guideline)" of every contact and via, Via1 to
   Via4 alike. Two readings that the four parts suggest:
   - **an intent** by which a block asks for the figure on a net's cuts
     beyond its matched devices', a sense resistor's, a reference's, a
     degeneration's, where the resistance's variation matters, held by
     the matched cuts' check on those nets and drawn by the rows and the
     lowering as they draw a matched device's;
   - **Via2 to Via4 on a matched device's nets**, which carry the same
     current as its first via1s.

   *Decided:* G9 as one later step, its cost measured first, as
   Commit 5e67809eb measured the first via1s, and decision 15 kept until then, the
   other nets' cuts "not possible" in the index while it stands. *Cost:*
   G9's, below. The bounds known before: 8b's probe drew every cut
   at 0.12 µm, 17 of 25 layouts at 1.9 % to 16.8 % more area and 8
   picture edits (decision 15); commit 5e67809eb's first via1s alone took up to
   +6.62 % (the current DAC) and +6.52 % (the mirror bank). An intent
   costs only the blocks that state it. Via2 to Via4 on matched nets
   would add pads on every via of those nets' stacks. *Alternatives:*
   leave decision 15 as it is, and G9 with it; every cut, as 8b's probe
   drew it (decision 15 rejected it for its area and 8 picture edits).
   *Built by G9, measured first:* the intent, as vocabulary,
   `ResistanceCritical`, which no block states: drawn on the candidates
   that the blocks' specs and READMEs suggest, it cost the Miller OTA's
   nulling resistor and the RC low-pass's resistor nothing, whose poly
   outweighs their cuts, and sky130A's power switch and buck stage 23.4 %
   and 25.9 %, past their area ceilings, for drops through many cuts in
   parallel. Via2 to Via4 on matched nets declined: 937 cuts on 15
   gf180mcuD layouts, 7 of 30 layouts that no longer drew, the double
   tail 15.6 % larger and the current DAC 9.0 %, and the low-offset
   OTA's unrelated metal short (decisions/schematics.md, "A block states
   its resistance-critical nets, ..."; decisions/verification.md, "A
   matched device's vias above its first via1s keep ...").
5. **The decision that records the index.** *Decided:* an entry in
   decisions/pdks_and_tools.md, "Sign-off": "Every rule that a PDK's
   sources say isn't checked, and every guideline, recommendation and
   criterion that they give, has a row of the PDK's rules index, by its
   ID, answered in four parts, intent, technique, check and outcome,
   each with what provides it, why it isn't possible or the step that
   would build it, or as the chip's, or as not applying with the
   descriptor's missing layer or class; a part that holds a figure says
   whose it is, and none is 'not possible' because the PDK gives no
   figure; a test fails on a flagged rule without a row, on a swept
   line without an answer and on a manual read at another commit than
   the pinned one." And in decisions.md, beside "Every PDK answers every
   hazard of `Signoff`, ...", two lines linking to it, as a change that
   adds a PDK, a check or a technique could go wrong without it: its
   rows must move with it. *Alternative:* the area entry alone (a
   change outside sign-off, as a rows technique like G3's, would not
   read it).
6. **How layout_coverage.md links to the rows.** *Decided:* step 1
   adds the rule IDs to the "Checks and remaining gaps" cell of each
   technique that a row's technique part names, and the test checks
   that each named technique exists and names the row. *Alternative:* a
   column of its own in layout_coverage.md's tables (62 rows edited,
   most of them with no rule); links from the index alone (a reader of
   layout_coverage.md wouldn't see which rules a technique serves).
7. **gf180mcuD's contact coverage, which estimates.md counts no gap.**
   gf180mcuD's sign-off file answers `contact_coverage` unchecked:
   "GF180MCU bounds no diffusion that a contact doesn't cover: its
   contact rules, CO.1 to CO.11, have no such rule". That is true of
   CO.1 to CO.11. estimates.md counts it among "no gaps", "which
   GF180MCU states no rule of", and that isn't: section 5's DMF.4 says
   that a column of contacts across a source or drain region is best
   and contacts at its corner the worst, and DFM.10 that a corner
   contact raises a matched device's drain resistance, guidelines
   without a figure that no deck checks. *Decided:* G20 in DMF.4's
   own form, the widest stretch along a gate that no contact reaches at
   a figure of Ledare's from CO.2a's contact space, which holds a corner
   contact on any region wider than a contact, and so DMF.4 and DFM.10
   alike,
   with estimates.md's entry corrected. The rows draw a column of
   contacts across every region (mos.py), so a block that they draw
   should meet it; the step measures that first. *Cost:* measured by G20.
   The sign-off checks already run as one action per layout and hold the
   contact coverage there, so no action is added. Their one program
   carries every PDK's estimates, so an edit of the estimate's figure
   reran the estimates file's compile, the extraction of the estimate's
   part and every layout's sign-off action on both PDKs, 69: sky130A's 31,
   and the 6 gf180mcuD layouts without a source or drain, wrote the same
   bytes, and the other 32 gf180mcuD reports changed, whose tests and
   sign-off tables read them again. The rows' layouts meet it, at worst
   0.29 µm; a region that a block's own `Layout.add` draws might fall
   short.
   *Alternatives:* SKY130's licon.12, 5.7 µm (another PDK's rule, of
   the same quantity), which passes a corner contact on any region
   narrower than 5.7 µm, so that it holds DMF.4 in part and DFM.10 not
   at all; estimates.md as it stands, its reason corrected to name
   DMF.4.
8. **14.1.4.1's guidelines on hot carriers, which estimates.md leaves
   unchecked.** estimates.md decided that aging has "Nothing to base a
   number on: no lifetime criterion, drift or aging model found", and
   lists it under "What it leaves out". 14.1.4.1 a, b and e are
   guidelines of a form, a longer channel than the least where a device
   conducts at a high V_DS, or in both directions, without a figure of
   high or of longer. A search could take the least channel wherever it
   buys speed or area, and nothing in Ledare would catch it: these are
   the rows whose check and outcome are both "not possible" and that a
   block's choice moves
   ([What the inventory comes to](#what-the-inventory-comes-to)). The
   coordinator's call, decided with estimates.md, admits a check's
   figure on any basis, and the user's words
   ([Where a PDK gives no figure](#where-a-pdk-gives-no-figure)) prefer
   a figure of Ledare's to none. *Decided:* G21, rough figures of
   Ledare's on the guidelines' own forms, the drain current and the
   \|V_DS\| of a least-length device (a), of the devices whose linear
   drive or transconductance a block states critical (b), and the
   reversal of an NMOS's drain current (e), held by the voltage check
   from the pool that it reads, "against Ledare's rough estimate",
   which a block declines or overrides with a reason; estimates.md's
   aging row revised for these guidelines' check alone, a drift model
   staying unchecked. 14.1.4.1 d, "Minimize switching time and current",
   is held in part by the spec's power and energy limits, and needs no
   figure of Ledare's. *Cost:* not measured. Which blocks fall short
   depends on the figures. The StrongARM's, the double tail's and the
   inverter's parameter files give most of their devices the least
   length on both PDKs, 0.15 µm on sky130A and 0.28 µm on gf180mcuD, and
   they switch across the supply; how much V_DS their activities give
   them while they conduct isn't measured. What falls short would be
   fixed, listed, declined or overridden. It follows estimates.md's
   step 3, which builds the loading of a check's estimates.
   *Alternative:* estimates.md's decision as it stands, the rows "not
   possible", with nothing to catch a least channel where hot carriers
   would age it.

   *Applied to G19:* 5.3 item 5, "avoid using large gate oxide areas as
   decoupling capacitors", is of the same kind: a guideline without a
   figure of large, whose outcome, the yield that the oxide's random
   defects cost, Ledare doesn't simulate, and which a search could
   exploit by a MOS capacitor where a MIM would take more area; neither
   PDK's documents give a figure, and this decision admits a rough figure
   of Ledare's on the guideline's own form. So the check holds the gate
   area of a block's MOSFETs wired as capacitors together, as devices in
   parallel cost the yield that one device of their area would, against
   10000 µm²: a gate oxide's defect density of 0.1 a cm², which
   Bearda's thesis (KU Leuven and IMEC, 2001) gives as present-day
   devices' requirement, at a yield loss of 1e-5, Ledare's choice, by the
   Poisson yield, exp(-D0 A) (decisions/verification.md, "A block's
   MOSFETs wired as capacitors, ..."). The row's outcome is an
   analytical estimate, not a simulation: the yield loss that the
   measured area gives by exp(-D0 A), which nothing computes, and which
   the figure sets at 1e-5 ([Its answer](#its-answer)). *Alternatives:*
   "not possible" (nothing would catch a MOS capacitor's area); a figure
   per device, as MIMTM.8b's single MIM or the MOSFETs' model bins bound
   one (devices in parallel would pass).

   *Built for a and e:* a check of its own, `hot_carriers`, a guideline,
   which reads each MOSFET's DC states from the pool and, over the
   activities, its static drain current, without its capacitances'
   currents, from a pool of its own, which adds 990 transients over the
   blocks and reruns no existing simulation. A device conducts where the
   current through its channel is 100 nA a square or more, the current at
   which the constant-current method reads a threshold (Ortiz-Conde et
   al., 2002), in the direction of its V_DS; a falls short where it
   conducts above half of its class's most |V_DS|, a rule of thumb, as the
   lucky-electron model's damage falls off exponentially with the field at
   the drain; and e where an NMOS conducts above it each way, as a pass
   gate does. The current alone would have made 19 NMOS bidirectional,
   each reversing at a few tens of mV past a rail, none a pass gate.
   *Measured* (2026-11-05): the logic gates' least-length devices conduct
   at 1.01 to 1.06 of their most |V_DS|, which any fraction flags, the
   comparators' at 0.68 to 1.02, the amplifiers' biased ones at 0.45 to
   0.68, and no NMOS conducts back above 0.03 of it; the blocks list their
   shortfalls, Not OK, quoting the reason that their own sources give for
   a least length where they give one, the double tail's for its sky130A
   pair and switches, and elsewhere saying that it is as drawn, not yet
   weighed, 96 entries on 8 targets: the inverter, its x3 variant and the
   buffer; the double tail and the StrongARM, with their variants; and the
   resistor preamplifier on sky130A. *Alternatives:* the nominal supply's
   share of the most, 1/1.1, as the fraction (it would pass every biased
   device at the least length); a hazard for each guideline (twice the
   actions, tests and opt-outs, for one device's findings).

   *Built for b* (commit d4ab10a8b): `AgingCritical(device)`, held as a
   ([schematics.md](../../internal/decisions/schematics.md#intents),
   [verification.md][hot-carrier-check]).
9. **Whether a figure of Ledare's reaches what estimates.md found no
   basis for.** estimates.md left without an estimate, after looking
   for a basis, well proximity ("Nothing confirmed to base a number
   on"), lithography and orientation, the dummies' etch with them ("No
   figure found for these processes"), and aging's drift ("no lifetime
   criterion, drift or aging model found"). The rows answer them "not
   possible" with those reasons (MP.4, MP.5, MP.7, SH.3, DMF.6, the
   aging rows), and their checks hold the rules that they serve, the
   matching test's same well edges, dummies and gate direction among
   them. *Decided:* estimates.md's decision as it stands: a figure
   with no basis at all would be one that no result could say how far
   to trust, where the checks already hold the layouts that the effects
   would punish. *Cost:* none. *Alternative:* the user widens the
   correction to them, a figure of Ledare's chosen with nothing behind
   it and named so, for estimates.md's form; each would need a reader
   too (a well-proximity model, a lithography model), which Ledare
   lacks, a proposal of its own (estimates.md, decision 10).
10. **When sky130A's `matched_cuts` reason is corrected.** Its reason,
    "SkyWater's periphery rules recommend no enclosure of a contact or a
    via beyond the rules that DRC checks", is true of the periphery
    rules, and the criteria page's TCONOVLP asks 0.12 µm of li over mcon
    "for reproducible contact resistance", which every sky130A layout
    draws at 0 ([SKY130](#sky130)). The answer is in the descriptor,
    sky130A.txtpb, as the rows read it (`IN_DESCRIPTOR`), not in the
    sign-off file. *Decided:* by G22, which changes the answer and
    its reason together; step 1 changes no answer, and the index names
    the reason wrong meanwhile. *Cost of the alternative:* an edit of
    the reason in step 1 is an edit of a value of the descriptor, which
    "reruns every layout and every check of both PDKs, as the blocks'
    generators load both descriptors" (decisions/pdks_and_tools.md, "A
    sign-off answer is in a file that only its readers load, ..."). An
    edit of gf180mcuD.txtpb reran 1,054 actions, 0.98 h of action time
    (decisions/pdks_and_tools.md, "A PDK's descriptor and sign-off file
    are compiled …" (commit 333a32fbf)); one of sky130A.txtpb isn't measured. That
    cost is the descriptor's structure as it stands, every drawing
    program loading the whole descriptor, its unchecked answers' reasons
    with it. A build step that extracted each reader's part, as the user
    suggested of a file's structure, would let a reason that no drawing
    program reads rerun its readers alone; that is a change of the
    descriptor's compile beyond this proposal, and the decision doesn't
    rest on the cost: G22 changes the answer and its reason together,
    where step 1 would change the reason of an answer that stays.
    *Alternative:* correct the reason in step 1, to "unchecked:
    SkyWater's criteria page asks 0.12 µm of li over mcon (TCONOVLP),
    which the rows don't draw".

    *Built by G22:* the answer and its reason changed together, as
    decided: sky130A.txtpb gives TCONOVLP's figure, li over an mcon by
    0.12 µm, its source in place of the reason, a guideline, which the
    rows draw and a block declines with its reason
    ([Later steps](#later-steps), G22).

## What it leaves out

- **The rules that the decks code.** The index isn't DRC's list; DRC
  holds them.
- **What the open decks may not code although the PDK says that its
  deck does**, and the rules that the pinned GF180MCU deck doesn't code
  and no source marks, beyond the rows that this reading gave them
  ([Decisions](#decisions), 3).
- **The readers that Ledare lacked**, each a proposal of its own
  (estimates.md, decision 10), as gf180mcuD's stress from the
  diffusion's length, on the SA and SB that diffusion_stress.md built.
- **Other PDKs.** A new PDK writes its index and its sources' parser
  with its descriptor, and the test fails until it does.

[hot-carrier-check]: ../../internal/decisions/verification.md#the-hot-carrier-check
