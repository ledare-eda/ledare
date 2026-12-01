<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a DRC package of its own, its decks tested rule by rule

Status: done, but for D8, which the user deferred. D0 to D7 and D9 to D11 are
built for the layers and devices that Ledare draws ([Steps](#steps)): D0,
Ledare's fixes (commit 2ce6a028c, commit 29c9802b7, commit a6e3f2544); D1, the
package's skeleton and its own sky130A deck's first 13 rules (commit fb1238c04,
commit b944e2ad1), with the agents' guidance for changing the package (commit
beea6b369); D2, the ledgers read in full and their coverage documents (commit
1231f43ac, commit 7be0b9bd0, commit f1125e651); D3, the rest of SKY130's (commit
4b792df84, commit 9201457f6); D4, GF180MCU's (commit 459b8d310, commit
dc0b6c0e0); D5, the fixtures of the rules that the PDKs' decks are relied on for
(commit a7640186c, commit ce2e81023, commit 834dfd3b0); D6, Magic's DRC taken
over and retired on sky130A (commit 585c40a3f); D7, pdk_rules.md's geometric
later steps (commit 4b792df84, commit 459b8d310, commit 2e2e11f62, Commit
9e7995de2, commit 834dfd3b0); D9, the remaining geometric cases of what Ledare
draws (commit 37a190a52, Commit 00cb875c1); D10, the antenna rules (commit
0dac9f3a6, commit 5e87b6659); and D11, the ledger's data that the index's
exceptions rest on (commit ec4aec4a5). Beside them, commit 9ad33480f read GF's
labelled markers, Commit 0946950ee gave the ledger's needs their schema, and the
commit b90bf30ab to commit 1c2a367d5 chain finished D2, pinning the published
sources with the ledgers' completeness test and indexing the PDKs' rules against
the ledgers, finished D1, restricting Ledare's visibility and running Ledare's
DRC through the package's decks, recorded the package's decisions and gave
guidelines a sign-off apart from rules.

D8, the decks' bugs reported upstream, is deferred by the user's decision below.
What it would report is recorded in `third_party/drc/upstream_bugs.txtpb`, none
sent upstream, for when D8 is taken up: 144 findings, 122 that the package's
work found in the DRC decks and the manuals ([The decks' bugs](#the-decks-bugs)
gives the reading's), and 22 that later work found in the PDKs' LVS decks, PCell
generation, Magic's GDS import and extraction, the models, the manuals'
extraction figures and the fill scripts. Of the 144, 58 are reproduced, 66
confirmed by source, 18 interpretations and 2 of medium confidence; 24 name a
patch of the repository's as their workaround.

The user's completion criterion (2026-11-04) is:

> In my view the work we're doing now is not complete until all of the hard PDK
> rules and all of the PDK recommendations are encoded, except in cases we
> really can't or it doesn't make sense

We read this as the condition for moving the proposal to `proposals/done/`:
every rule left out must answer why it cannot be done or does not make sense. It
holds. Each PDK's ledger, `third_party/drc/<pdk>/rules.txtpb`, reads every rule
of the PDK's pinned documents, none left unread: its `sources_test` holds each
published row, source file and normative line to an entry or to why it states no
rule, its `not_yet_read.txtpb` lists none, and its `coverage.md` counts none.
Each entry says how much the configured decks check of it, names each case that
they don't check with its reason, and says why if it doesn't apply, as its
`rules_test` holds. Ledare's index, `ledare/pdk/<pdk>_rules.txtpb`, answers each
such case of a rule that applies to what Ledare draws, by a check of Ledare's
or, with why, as the chip's, absent, unchecked or asking nothing of a block, and
`<pdk>_rules_test` fails on a case that it doesn't answer. No answer waits: no
case is `not_yet`, and every step of `rules_steps.txtpb` is built.
[pdk_rules.md](pdk_rules.md)'s status gives the index's answers that say why no
check holds a rule.

| PDK | Ledger entries | Not yet read | Ledger cases that the index answers | By a check of Ledare's | Waiting |
| -- | -: | -: | -: | -: | -: |
| sky130A | 1,364 | 0 | 898 | 61 | 0 |
| gf180mcuD | 1,175 | 0 | 750 | 151 | 0 |

The same day, the user limited the scope and moved what goes beyond geometry to
Ledare:

> For now, let's limit the scope to rules that Ledare needs, short of "a DRC
> check tool that has actually good decks".

> Also, let's defer D8 for now.

> For the rules and guidelines that go beyond geometry, I think we could add
> those things to pdk_rules.md instead, and keep drc_package.md to
> geometry-level DRC checks, and pdk_rules.md to checks that need tighter
> integration with Ledare.

We read these as the proposal's scope:

- The package codes what a GDS's geometry shows, on the layers and devices that
  Ledare draws. A rule of a layer or a device that Ledare doesn't draw stays a
  named exception in Ledare's index, `absent`, which its test fails once Ledare
  draws it; the package doesn't code it for its own sake.
- What needs more than the GDS carries, a net's voltage, a device's class, a
  simulation, an extraction or a statement of Ledare's, is Ledare's, a step of
  pdk_rules.md: [Decisions](#decisions), 3, as revised.
- D8 waits.

The user's 2026-11-03 guideline direction ([Steps](#steps), after D11)
superseded the draft that treated DMF.5 as a gating rule. Commit 2e2e11f62 built
separate guideline decks, labelled by purpose, with ledger kinds, purpose
attributions and separate report totals for rules and guidelines. Commit
1c2a367d5 (I5) separates Guidelines from Rules in Ledare's sign-off table: a
guideline is on by default, and a block declines one by its ID, with a reason
and a pin of each output's findings' count. Commit 2fefead21 split merged-layer
guideline categories by checked layer or cut and conductor pair. Commit
ebbba45ac made SKY130's 21 NC-flagged entries guidelines, its 41 in all;
SkyWater's key says "Rule not checked by DRC. It should be used as a guideline
only."

This proposal takes up [pdk_rules.md](pdk_rules.md)'s decision 3 alternative, "a
comparison of every rule of both manuals with the open decks' code", and amends
its index as decision 4 describes.

The user, on 2026-11-02, told that some of SKY130's rules that SkyWater's own
deck checks are coded by neither deck that Ledare runs:

> This sounds like an issue. Am I right that this means that there are still
> checks that are published in the PDK in one form or another, but Ledare will
> not check them, neither via Magic/KLayout DRC nor through its own checks, even
> after all aforementioned proposals are implemented?

> Can you please go through this and make a new proposal for it

and, once the reading had shown how much the two open decks miss:

> I'm starting to think it would be nice to have, almost as a separate project
> from Ledare, a DRC check tool that has actually good decks for SKY130 and
> GF180. Maybe also checks beyond pure geometry, which it can do with additional
> input (electromigration, voltages etc). Maybe this is overengineering, not
> sure

> I still haven't proven Ledare's flow end-to-end (give an agent a spec for a
> block, get a fabrication-ready and validated design out), and I want to avoid
> excessive excursions from that goal

> Your MR count estimate is about 15 MRs for the separable package approach.
> That sounds like a reasonable cost to me tbh. [...] Keeping things separate
> and structured more nicely will not take a lot of time before it pays off I
> think

and, of what the package should say of itself:

> If the goal is that this should be separately usable from Ledare, I think it
> would be very beneficial to have very clear documentation, per PDK, for what
> rules the deck checks fully/partially/not at all, and a reason for it, or
> perhaps have the rules grouped by these * reason. For example, many rules will
> not be included because they are not geometric rules so they're out of scope
> for a DRC check that only takes GDS as input.

> This sounds good, but I would prefer if this was done so that drc/ does not
> name Ledare

> I think it's ok to restrict Ledare's visibility, it's good to enforce the
> dependency directions.

> I think it would also be good if the ledger in drc/ is actually complete, as
> in includes all of the rules of the PDK, such that Ledare (or someone else)
> can use it to check that with the specific list of additional checks that
> Ledare performs, and with named exceptions (e.g. the whole-chip rules), the
> check coverage is actually complete.

> The named exceptions may also include things that Ledare never does, for
> example device types that Ledare never draws. That way it will be easy to know
> that if that device type is added, and the relevant exceptions are removed
> from that list, the coverage is now complete

> On decision 11: I think doing it by rule is ok, the additional maintenance
> burden is likely small because the rule set rarely changes.

> I think the completeness check, the actual logic there, can be in Ledare. It's
> enough for drc/ to present the data in a clear format. Completeness might be
> subtly different things for different users

The body's measurements, coverage verdicts, appendices and merge-request
estimates describe the proposal's baseline when it was written, and are kept as
they were; this status, the package's ledgers and Ledare's index describe what
was built.

## Summary

Ledare's DRC runs the decks that the PDKs ship: on sky130A, Magic's `drc(full)`
and KLayout's `sky130A_mr.drc`; on gf180mcuD, GF180MCU's KLayout deck.
SkyWater's own deck, which checks a GDS "as part of the acceptance criteria for
GDS data" (rules/errors.rst), is Calibre's, "available from SkyWater directly
under NDA" (known_issues.rst). The two open decks were written from the
published rules by others, and nothing in Ledare compared them with those rules.
This proposal's reading did, rule by rule and by meaning, for every rule of a
layer that Ledare draws ([The reading](#the-reading); every verdict is in
[the appendices](#appendix-a-sky130)):

|  | SKY130 | GF180MCU |
| -- | -- | -- |
| Rules of the tables of the layers that Ledare draws | 329 of the periphery rules' 601 entries | 216 |
| That apply to what Ledare draws | 161 | 162 |
| Checked in full by the decks | 112 | 128 |
| Checked in part | 21 | 25 |
| Not checked at all | 28 | 9, each on GF's "Rules not coded" (drm_16), which pdk_rules.md's index answers |

**Of SKY130's 49 that no deck checks in full, sky130A layouts that Ledare draws
today break three; a fourth by its words, poly.9; and a fifth, capm.10, by a
reading of a rule that SkyWater publishes as N/A here**
([What Ledare's layouts break](#what-ledares-layouts-break)):

- **licon.9**, "Spacing, no overlap, between poly_licon and psdm", 0.11 µm, of
  poly licons outside RPM, which SkyWater checks (errors.csv r746, "0.11 min.
  spacing of polyLicon1OutRpm & psdm", and r747, "polyLicon1OutRpm must not
  overlap psdm"): 16 of the 22 sky130A layouts with transistors have gate
  contacts under PSDM or within 0.11 µm of it, as the rows draw one implant over
  each run of rows, to halfway between runs (power_switch 160 of its 160 gate
  contacts, ota_low_offset 494 of 1003). Magic checks a poly contact against
  p-diffusion, which it takes PSDM to hug; the KLayout deck has no licon.9.
- **licon.2c and npc.5**: res_high_po strips 0.21 µm apart put their slots 0.37
  µm apart, against 0.51, and merge their NPC across the gap, against its most
  enclosure of 0.095 µm, in every resistor of more than one strip
  (voltage_divider, voltage_divider_units2_2, miller_ota, resistor_preamp).
- **poly.9**, "Poly resistor spacing to poly", 0.48 µm, which the PDK's
  generator draws between res_high_po's strips, though it draws the generic poly
  resistor's 0.21 apart, and which Magic holds at 0.21 between precision
  resistors, as Ledare draws them.
- **capm.10**, that nothing straddles a MiM's top plate, which SkyWater
  publishes as N/A, written for capm on met2: rc_lowpass's vss runs on met1
  across its capacitor's edge ([Decisions](#decisions), 10).

So **sky130A layouts that pass every deck that Ledare runs aren't yet
fabrication-ready by SkyWater's published rules**, which bears directly on the
end-to-end goal. Of the other 44, a block's parameters or placement reach ten (a
MiM's aspect ratio and area, the MOSFETs' allowed W and L, huge metal's attached
features, implants between cells), and Ledare's drawing holds 34, four of which
a check of Ledare's holds too, and licon.4 in part. On GF180MCU the deck codes
every rule that GF doesn't list as uncoded; 25 it codes in part, at the edges of
a rule's scope, and no gf180mcuD layout of Ledare's breaks one today: nine
depend on how cells are placed, or on a wire's width.

What it proposes:

- **Fixes that don't wait for the package** (step 0): the rows' PSDM kept 0.11
  µm from poly contacts; res_high_po's strips 0.48 µm apart, poly.9's figure,
  which licon.2c and npc.5 need anyway (0.35 and 0.46 at least); and, by
  decision 10's reading, other nets' conductors kept off a MiM's edge. Each a
  merge request of Ledare's that measures its cost first.
- **A DRC package apart from Ledare**, at `third_party/drc/`, that depends on no
  circuit or framework package and names no user of it, Ledare included: it owns
  each PDK's ledger of rules, complete, every rule of every document of the
  PDK's that states one, with how much its decks check of it and, for what they
  don't, why, and a document of it per PDK, the rules grouped by both; runs
  every geometric deck, the PDK's and one of its own per PDK, which codes what
  the PDK's decks miss; and tests each rule that it relies on with a fixture
  that breaks it and one that meets it. Ledare's DRC calls it, and its report is
  DRC's ([The package](#the-package)).
- **Its first step is the narrow slice** that bears on the end-to-end goal: the
  package's skeleton, and its sky130A deck with the rules that Ledare's layouts
  broke or that a block's parameters reach, each with its fixtures. The ledger,
  the rest of the rules, the fixtures of the rules that the PDK's decks check,
  Magic's DRC taken over and retired on sky130A, and GF180MCU's follow, about 17
  merge requests in all, and D9 to D11, about six more, take the rows that
  Ledare's index had answered unchecked ([Steps](#steps)).
- **What stays in Ledare**: the checks that need more than a GDS carries, a
  net's voltage, a device's class, a simulation, an extraction or a statement of
  Ledare's: electromigration, the voltages at DC states and in activities, a
  space by the voltage between two nets, a device's W and L against its class's
  table, matching, the hazards' figures and estimates, and the intent, technique
  and outcome of pdk_rules.md's rows. The package's line is what a GDS's
  geometry shows ([Decisions](#decisions), 3, as the user revised it on
  2026-11-04).
- **Ledare's coverage, shown complete, in Ledare**: pdk_rules.md's index
  answers, rule by rule, every rule that the package's decks don't check in
  full: by a check of Ledare's, by a later step, or by a named exception, the
  chip's, or a layer or a device that Ledare doesn't draw (a 5 V device's `hvi`,
  deep n-well), and its test holds the answers complete against the ledger. When
  Ledare draws more, the index's test fails on the exceptions of what it now
  draws, and once they are answered again, by checks, the coverage is complete
  again ([When Ledare draws more](#when-ledare-draws-more)).

## How the gap arose

- **The open decks were taken as SkyWater's.** "SKY130's signoff deck is
  Magic's" (decisions/verification.md, "The PDK's descriptor names its DRC
  decks: ..."), and sky130A.txtpb calls Magic's `drc(full)` "the PDK's signoff
  deck". It is open_pdks' deck. SkyWater's is Calibre's, whose checks errors.csv
  lists, 1,556 of them, by rule name. The entry added KLayout's deck for what
  Magic doesn't read, the implants and NPC, but only for what that deck checks
  of them, width and space; it noted that NPC's enclosure of poly contacts
  (licon.15) is in neither deck, "so only the descriptor's rule, with which rows
  and resistors draw NPC, keeps it". That was one rule of 49.
- **Each list since read Ledare's own.** signoff.md's catalogue is of hazards, a
  check of Ledare's each, and a geometric rule is no hazard: DRC's line in the
  sign-off table stood for every rule of a deck. pdk_rules.md's index is of the
  rules that a PDK's sources say aren't checked (flagged NC, A, RR or RC,
  guidelines, criteria), and set this comparison aside (its decision 3).
  framework_feedback.md's "Nothing checks a PDK descriptor against its deck's
  rules" compares the descriptor's figures with the deck's, not the manual's
  rules with the deck.
- **Nothing tested a deck's claim.** A rule that a deck names was taken as
  checked: Magic's message "(licon.16)" is on a check that can never fire
  ([The decks' bugs](#the-decks-bugs)).

So a rule that the manual flags as checked, and that the open decks don't code,
had no way into any list, and Ledare's drawing could break it unseen, as licon.9
shows.

## The reading

### Sources

- **SKY130**: SkyWater's periphery rules, google/skywater-pdk at 7198cf64, from
  the per-section CSVs that periphery-split-csv.py writes
  (docs/rules/periphery/p0\*.csv: each rule's description, flags, value and
  unit); errors.csv, SkyWater's list of its deck's checks, which splits a rule
  into its checks, often with figures (r530, "0.48 min. spacing of poly resistor
  & poly"); the flags' legend at the top of periphery-rules.rst. The decks at
  the pinned PDK, open_pdks f6eeac7d (MODULE.bazel):
  `libs.tech/magic/sky130A.tech` (SHA-256 f23e3f5a...) and
  `libs.tech/klayout/drc/sky130A_mr.drc` (caf4a6b0...).
- **GF180MCU**: the design manual's tables, google/gf180mcu-pdk at de3240d7,
  whose design manual is a897aa30's, as pdk_rules.md read them; the deck at the
  pinned PDK, open_pdks 1e355470 with Ledare's patch,
  `libs.tech/klayout/tech/drc/gf180mcu.drc` and its `rule_decks/*.rb`.

### How each rule was read

Each deck as Ledare runs it (eda.py):

- **Magic**: `gds maskhints RPM`, `gds read`, `drc style drc(full)`,
  `drc euclidean on`, `drc check`. Only the rules of the DRC section's `(full)`,
  `(fast),(full)` and `*` variants run. Magic reads a GDS through its cifinput
  style, which turns cuts into contact tiles and drawn implants into device
  types, so a rule about a cut or an implant can be held by a rule on a tile
  type, or by none; the reading traced each through cifinput and the templayers
  of cifoutput's `style drc` that its `cif` rules check.
- **KLayout**: SKY130's deck with `feol`, `beol` and `offgrid` true and `seal`
  false, `floating_met` and `sram_exclude` unset, so false; GF180MCU's with
  `variant=D` (five metals, MetalTop 11K, MIM option B) and
  `decks=all,-density`. Code under a switch that Ledare leaves off doesn't run.

A rule was matched to the decks' code by its meaning, never by its name alone:
the decks often cite another rule's name, a sum of names ("via2.1a + 2 \*
via2.4"), or a name of their own (KLayout's "MR_licon.SP.1" is licon.2). A deck
checks a rule **in full** where every check of it, errors.csv's split where it
has one, is coded at the manual's figure or stricter, in the cases that the
rule's words cover; **in part** where a check, a case or the figure falls short;
**not at all** where nothing reads it. The decks' figures were compared with the
manual's and errors.csv's: they agree but where
[The decks' bugs](#the-decks-bugs) says.

What Ledare's layouts hold was read from its code, and measured in 28 sky130A
GDS files of Ledare's blocks that a build at 1acb6249 had left (749b9e20 and
three commits that change no golden file), read by a script of the reading's,
not by a deck.

### What applies

Ledare draws every shape itself, in the periphery, on the layers that its
descriptors name, and nothing else. On sky130A: diff, tap, nwell, poly, licon,
li, mcon, met1 to met5 and their vias, nsdm, psdm, npc, capm with via3 on it,
and rpm and the poly res id (66/13) of res_high_po; its devices nfet_01v8,
pfet_01v8, res_high_po_0p35 and cap_mim_m3_1. On gf180mcuD: COMP, Nwell, Poly2,
Nplus, Pplus, SAB, Contact, Metal1 to Metal5 and their vias, the MIM's FuseTop,
CAP_MK, RES_MK, NDMY and HRES; its devices the 3.3 V MOSFETs, ppolyf_u_1k,
ppolyf_u and cap_mim_2f0fF. So a rule doesn't apply where it needs what neither
draws:

- a layer or area that the descriptor's layout doesn't have: on SKY130,
  areaid.\* (the core, the standard cells, the test structures of areaid.mt),
  hvi, dnwell, lvtn, the seal ring, the RF FETs of Table H5, diff:rs, the other
  res_high_po widths (rpm.1c to 1f, 1h to 1k); on GF180MCU, DNWELL, LVPWELL,
  DUALGATE (every `_MV` rule), LRES, the well and COMP resistors;
- a back end that isn't SKY130's aluminium one (the 59 copper-only rules), or a
  value of N/A in this flow (m3.3a, m3.3b, m3.5, m3.5a, m4.4, via2.1f); but not
  capm's twelve, all N/A as written for capm on met2, which the decks hold for
  sky130A's MiM on met3 at figures of their own, and which this reading counts
  as applying by the decks' reading of them ([Decisions](#decisions), 10);
- what pdk_rules.md's index answers: a rule flagged NC, A or RR, each a row
  there. A rule flagged RC, "Recommended rule at the chip level, required rule
  at the IP level", applies to a block, which is IP, and is a row there too
  (x.22);
- what is the chip's: density, pads, scribe and die corners.

The 272 entries of SKY130's sections of layers that Ledare doesn't draw (hv\*,
denmos, depmos, vhvi, uhvi, pwres, mf, vpp, photo, ...) don't apply either;
[When Ledare draws more](#when-ledare-draws-more) lists them by what would bring
them in.

### How far to trust it

The decks were read, not run: their sources, and Magic's and KLayout's own
sources (Magic 8.3.685, KLayout 0.30.12, in the Bazel cache) where a command's
meaning decided a verdict, as KLayout's `with_angle`, which selects corners, or
Magic's tokenizer, which reads capm.7's unterminated quote to the line's end and
loses no rule. Most verdicts are firm; those that rest on Magic's contact model,
on a templayer, or on a rule whose scope its words leave open (huge metal "wider
than 3 µm" against SkyWater's "min. W and L 3") are less so, and the appendices
mark them. The package's fixtures confirm each rule that it relies on by running
it ([Its tests](#its-tests)).

## What the reading found

### What Ledare's layouts break

On sky130A, from Ledare's code and the 28 files:

- **licon.9, in 16 of the 22 layouts with transistors.** The rule reads
  "Spacing, no overlap, between poly_licon and psdm; In
  SKY130DIA/SKY130TMA/SKY130PIR-10 flows, the rule is checked only between
  (poly_licon outside rpm) and psdm", and SkyWater's checks are of
  "polyLicon1OutRpm" (r746, r747), so a resistor's head contacts, under their
  strip's PSDM as the PDK's generator draws them too, are out of it; the counts
  below are of the gate contacts. PSDM is the drawn layer: errors.csv names a
  drawn layer apart from the mask that SkyWater derives from it (r11, "off 0.005
  grid psdm vertex", against r98's cpsdm), the rules say npcm where they mean
  NPC's mask (npc.5), and x.9 allows a mask's added and dropped shapes in the
  core alone, so that in the periphery the mask is the drawn PSDM. The rows draw
  one implant over each run of rows of one implant, across everything between
  its rows, and two runs meet halfway between their diffusions
  (`stacking._implants`, `_boundary`). sky130A sets no `implant_gate_poly_nm`,
  so the gates' heads between rows don't move that line. So a PMOS row whose
  heads face another row has its own gate contacts under its PSDM, and an NMOS
  row whose heads face a p-tap or a PMOS row has their PSDM within 0.11 µm of
  its contacts unless the two diffusions are 1.03 µm apart, 1.71 µm for heads of
  two rows of contacts. The descriptor's 0.235 µm from a poly contact to
  p-diffusion holds 0.11 only where PSDM stops 0.125 past its diffusion, as
  Magic's model of it does. Gate contacts under PSDM: power_switch 160 of 160,
  ota_low_offset 494 of 1003, mirror_bank 382 of 1146, miller_ota 103 of 161,
  ota 52 of 151, double_tail 12 of 28 (double_tail_authored 12 of 26), ota_fast
  6 of 63, dac_comparator 4 of 34, strongarm 4 of 34 (and
  strongarm_four_tracks), buffer 3 of 6, inverter 2 of 4, inverter_x3 1 of 2,
  resistor_preamp 2, with 4 more 0.10 µm from it; current_dac's 382 are 0.015 µm
  from it. Only the six current_mirror variants, their heads away from their
  taps, hold it. The counts are the same in byte-identical GDS of two builds, at
  749b9e20 and 1acb6249.
- **licon.2c and npc.5, in every resistor of more than one strip.** Strips are
  drawn 0.21 µm apart (`space_nm: 210`), so their slots are 0.08 + 0.21 + 0.08 =
  0.37 µm apart, against licon.2c's 0.51; and their NPC, 0.095 µm past each
  strip, is 0.02 µm apart, under npc.2's 0.27, so the drawing merges it, leaving
  NPC more than npc.5's 0.095 µm from either strip, which npc.5 allows only at
  the slots' short edges. They hold from 0.35 µm and 0.46 µm apart.
  voltage_divider (3 strips, both variants), voltage_divider_units2_2 (4, both
  variants), miller_ota's RZ (3) and resistor_preamp's R1 and R2 (6); rc_lowpass
  draws one.
- **poly.9, by its words.** "Poly resistor spacing to poly or spacing (no
  overlap) to diff/tap", 0.48 µm; errors.csv's r530, "0.48 min. spacing of poly
  resistor & poly". The PDK's generator draws res_high_po's and res_xhigh_po's
  strips 0.48 apart (`res_spacing 0.48`, libs.tech/magic/sky130A.tcl), but the
  generic poly resistor's, the device that poly.3 names "poly resistor", at
  poly's own space, 0.21 (`res_spacing $poly_spacing`); Magic holds "Distance
  between precision resistors" at 0.21 µm, citing poly.2. Ledare draws so
  ("poly.2, with the markers merged") and holds 0.48 to its tap alone. By the
  rule's words, the same four blocks break it; by Magic's reading, and the
  generator's for the generic resistor, none. Strips 0.48 µm apart meet all
  three rules either way ([Decisions](#decisions), 7).
- **capm.10, in rc_lowpass, by the decks' reading** ([Decisions](#decisions),
  10). The rule, "capm must not straddle nwell, diff, tap, poly, li1 and met1",
  is N/A as published, as every capm rule is, written for capm on met2. Nothing
  keeps other nets' li or met1 off a top plate's edge: a block's route, as the
  lowering's, avoids its met3 bottom plate alone. rc_lowpass's vss, on met1 from
  R's tap rail to vss's column (`layout.route`, rc_lowpass_layout.py), runs 0.14
  µm inside C's top plate along its bottom edge and out past both sides.

What a block's parameters or placement reach, though no layout does today:

- **capm.6 and capm.12**: a capacitor's W and L have minimums alone (2 µm), so
  any aspect ratio and area can be drawn; the criteria page's MiM_AR is 20, and
  SkyWater gives capm.12 no figure. Every capacitor today is square,
  rc_lowpass's 20 by 20 µm the largest.
- **poly.X.1**: W and L are held to their minimums and the grid alone, not to
  the MRGA's list (spec 001-02735), which isn't published.
- **m1.3a, m2.3a, m3.3c and m4.5a**: a stated wire or rail width of 3 µm or more
  makes huge metal, whose attached features keep the plain space alone; on met3
  and met4 the MiM's plates are huge already, and hold it today.
- **n/psd.7, n/psd.8 and rpm.6**: they hold within a frame; between cells placed
  side by side, or passives placed by hand, nothing spaces the implants or keeps
  RPM off NSDM.

On gf180mcuD, no layout breaks a rule that its deck checks in part. Nine depend
on placement or parameters: between two cells that `Layout.side_by_side` places
without `abut`, nothing holds an implant's space to the other type's COMP
(NP.3c.I, NP.3c.II, PP.3a, PP.3c.I, PP.3c.II) or a resistor's SAB, RESISTOR or
body to other Poly2 (SB.5a, PRES.4, HRES.5); and a 4 by 4 via array, which a
wire about 2.2 µm wide makes, can meet another via's row at 0.26 µm (Vn.2b),
where today's widest wire, power_switch's 1.5 µm, makes 3 by 3.

Ledare's own checks hold four of SKY130's 49, and one in part: `Layout.finish`
the grid (x.1b), the pins (x.5) and floating conductors (x.22); `pdk.py` and LVS
res_high_po's width (rpm.1b); and `Layout.finish`'s cuts licon.4 in part, as it
rejects a cut that joins fewer than two conductors, so that a licon on poly and
diff with no li passes. Ledare's data model, rectangles alone, holds the angles
(x.3, x.3a). The rest hold by how Ledare draws, which nothing checks.

### SKY130: the rules that no deck checks in full

Each with what the decks check of it, what Ledare's drawing does, and the step
that checks it ([Steps](#steps)). "Holds" is by Ledare's drawing, which nothing
checks unless the cell says so.

| Rule | SkyWater's rule, figure | What the decks check | Ledare today | Step |
| -- | -- | -- | -- | -- |
| licon.9 | A poly licon outside RPM to PSDM, no overlap, 0.11 µm | Magic: a poly contact 0.235 µm from p-diffusion, not the drawn PSDM. KLayout: none | Broken in 16 of 22 layouts | D0, D1 |
| licon.2c | Side-by-side slotted licons, 0.51 µm | None | Broken: slots 0.37 µm apart in every resistor of more than one strip | D0, D1 |
| npc.5 | NPC's most enclosure of a slotted licon's poly, 0.095 µm | None | Broken: merged NPC between strips 0.21 µm apart | D0, D1 |
| poly.9 | Poly resistor to poly, and to diff and tap, 0.48 µm | Magic: 0.48 to other poly, diff and tap; 0.21 between precision resistors (as poly.2). KLayout: none | Broken by its words (strips 0.21 µm apart); held by Magic's reading, and the PDK generator's for the generic resistor | D0, D1 |
| capm.10 | Nothing straddles a top plate (N/A as published) | None | Broken in rc_lowpass by the decks' reading: vss on met1 across C's edge | D0, D1, by decision 10 |
| capm.6 | A MiM's aspect ratio, N/A here; the criteria page's MiM_AR, 20 | None | A block's W and L reach it; every capacitor is square today | D1 |
| capm.12 | A MiM's most area, N/A | None | A block's W and L reach it; no figure published | D1, its figure looked for first |
| poly.X.1 | Each FET's W and L as spec 001-02735 (MRGA) lists them | Magic: the least W, 0.42, and L, 0.15. KLayout: none | Held to the minimums alone; the list isn't published | D3, a basis looked for in the models' bins |
| m1.3a | Met1 to a feature attached to huge met1, 0.28 µm | Both in part: one deck each misses a case at a corner; errors.csv's r790 describes no wider | No huge met1 today; a stated width of 3 µm makes some | D1 |
| m2.3a | As m1.3a, met2 | As m1.3a (r820) | As m1.3a | D1 |
| m3.3c | A feature attached to huge met3, for its first 0.4 µm, 0.4 µm | Both in part at corners; r866 describes no wider | MiM bottom plates are huge; held today | D1 |
| m4.5a | As m3.3c, met4 | As m3.3c (r884) | MiM pads are huge; held today | D1 |
| n/psd.7 | An implant to the opposite type's diff or tap, 0.13 µm | None | Holds within a frame; between cells placed side by side, nothing spaces it | D1 |
| n/psd.8 | NSDM and PSDM not both over a tap | KLayout: over diff, not tap. Magic: none | As n/psd.7 | D1 |
| rpm.6 | RPM to NSDM, 0.2 µm | Magic: to N+ diffusion at 0.325, not the drawn NSDM. KLayout: none | As n/psd.7 | D1 |
| x.1b | Every vertex on the 5 nm grid | KLayout: every layer that Ledare draws but capm, 66/13 and the pins. Magic: none (it snaps as it reads) | Holds; `Layout.finish` checks it | D3 |
| x.3 | Other layers' angles, multiples of 45° | Both in part: KLayout selects corners, so off-45° edges pass on nwell, the implants, NPC and RPM, and it has no angle check on 66/13 | Holds: Ledare draws rectangles alone | D3 |
| x.3a | As x.3 | As x.3 | As x.3 | D3 |
| x.5 | Pins within their drawing | None | Holds; `Layout.finish` checks it | D3 |
| x.10 | No licon on a poly res id | None | Holds: 66/13 is the body, the slots start at its end | D3 |
| x.22 | No floating poly, li, metal or capm; flagged RC, "required rule at the IP level", and pdk_rules.md's row | None (KLayout's runs under `floating_met`, off) | Holds; `Layout.finish` checks it | Ledare's, `Layout.finish` |
| difftap.4 | A tap butted to diffusion, 0.29 µm | Magic: of the opposite type alone | Holds: Ledare butts no tap | D3 |
| difftap.5 | A tap between two diffusions, 0.4 µm | As difftap.4 | As difftap.4 | D3 |
| difftap.6 | Diff and tap not past their abutting edge | As difftap.4 | As difftap.4 | D3 |
| difftap.7 | An abutting edge to another edge, 0.13 µm | Magic at 0.125, of the opposite type alone | As difftap.4 | D3 |
| difftap.8 | P+ diffusion in n-well by 0.18 µm | Magic: p+ diffusion outside n-well is read as a tap (an undefined layer) | Holds: each PMOS row's well | D3 |
| n/psd.5a | An implant's enclosure of diff, 0.125 µm | None (Magic folds the implants into its types) | Holds | D3 |
| n/psd.5b | Of a tap, 0.125 µm | None | Holds | D3 |
| n/psd.6 | An implant to a butting edge | None | Holds: nothing butts | D3 |
| n/psd.9 | Diff and tap each under its implant | Magic in part | Holds | D3 |
| n/psd.10a | NSDM's least area, 0.265 µm² | None | Holds by the sizes drawn | D3 |
| n/psd.10b | PSDM's least area, 0.255 µm² | None | Holds | D3 |
| n/psd.11 | An implant's least hole, 0.265 µm² | None | Holds: no holes | D3 |
| npc.4 | NPC to a gate, no overlap, 0.09 µm | None | Holds: 0.135 µm at least | D3 |
| poly.12 | Poly outside n-well not over a tap | None (Magic reads the overlap as an empty hole) | Holds: tap rows hold no poly | D3 |
| rpm.1b | res_high_po_0p35's width, 0.35 µm, least and most | Magic: the least (as "P+ poly.1a") | Holds; `pdk.py` and LVS check it | D3 |
| rpm.1g | One licon in each head | None | Holds: one slot | D3 |
| rpm.3 | RPM's enclosure of the resistor, 0.2 µm | None | Holds | D3 |
| rpm.4 | PSDM's, 0.11 µm | None (a missing PSDM shows in LVS) | Holds | D3 |
| rpm.5 | NPC's, 0.095 µm | None | Holds | D3 |
| licon.1b | A slot's width, 0.19 µm | None (Magic reads a head as one contact) | Holds | D3 |
| licon.1c | A slot's length, 2.0 µm | None | Holds | D3 |
| licon.2b | Two slots end to end, 0.35 µm | None | Holds: 4.3 µm at least | D3 |
| licon.2d | A slot to a square licon, 0.51 µm | None | Holds: 0.56 µm at least | D3 |
| licon.4 | A licon on li and on poly, diff or tap | Magic in part: one without either is dropped as it reads | Holds; `Layout.finish` in part, as a cut on poly and diff without li joins two conductors | D3 |
| licon.15 | NPC's enclosure of a poly licon, 0.1 µm | None (KLayout's "licon.6" is the core's) | Holds by the descriptor's rule | D3 |
| licon.16 | Every tap and source holds a licon | Magic's check can never fire (a bug) | Holds | D3 |
| licon.18 | NPC over every poly licon | None | Holds | D3 |
| capm.3 | Met3 under every top plate | Both in part: a plate with no met3 at all | Holds | D3 |

### SKY130: what the decks check, and what doesn't apply

Of the 161 rules that apply, the decks check 112 in full: 45 both, 35 KLayout's
alone, 30 Magic's alone, and 2 the two together, x.2's angles and licon.6, which
KLayout's licon.1 holds to 0.17 µm squares, so that a straddling licon trips
Magic's width rule. KLayout's alone are mostly the cuts' (via.1a to via4.4,
licon.2, ct.2, the capacitor's via3), whose sizes, spaces and enclosures Magic
doesn't see inside an array; Magic's alone are mostly diffusion's, tap's and
poly's (difftap.\*, poly.4 to poly.11, licon.5 to licon.14), which the KLayout
deck doesn't code beyond width and space.

Of the 168 entries of the drawn layers' sections that don't apply: 59
copper-only; 22 flagged NC, RR, A, LVS or F, pdk_rules.md's index's, or RC and
of a die's density, m1.- to m4.-, whose windows need a waffle-drop layer that a
block doesn't draw; 13 of areaid.mt; 9 of value N/A; 8 of the seal ring; 7 of
named SkyWater cells; 6 of the core or the standard cells; and 44 of another
layer, area or device that the descriptor doesn't have (dnwell, UHVI, lvtn,
diff:rs, the RF FETs, the varactors, the other res_high_po widths, dummy_poly
texts, switches that Ledare leaves off).

sky130A's capm rules are all N/A in the periphery rules, which describe capm on
met2, and errors.csv has no capm.\* check, its only lines on a MiM x.18a's and
x.18b's, capm and cap2m to moduleCutAREA (r326 to r328). This reading counts the
twelve as applying, by the decks' reading of them for capm on met3
([Decisions](#decisions), 10). The decks' capm figures, capm.1's 1.0 µm and
capm.2a's 0.84, have no published source that the reading found; the criteria
page gives a MiM's least dimension and space as 2 and 0.84 µm (CAPMCD, CAPMCDSP)
and its aspect ratio as 20 (MiM_AR), and sky130A's capacitor class draws 2 µm at
least, the PDK's generator's least.

### GF180MCU

The deck codes 128 of the 162 rules that apply in full. The 9 that it doesn't
code at all are GF's own list of rules not coded (drm_16): the guidelines PL.3b,
CO.6.III, Vn.3.iii, Vn.4.iii, G.MIMTM and DE.1, and the current densities PL.10,
PRES.8 and HRES.11, which pdk_rules.md's index answers. The 25 that it codes in
part, each at the edge of the rule's scope; no gf180mcuD layout of Ledare's
breaks one today:

| Rule | GF's figure | What the deck misses | Ledare today | Step |
| -- | -- | -- | -- | -- |
| DF.6 | 0.24 µm | A gate whose Poly2 runs off the COMP's end, with no source or drain on that side | Holds: every gate crosses its COMP | D4 |
| DF.11 | 0.3 µm | A short butting edge from a jogged implant boundary (it checks the COMP's width) | Holds: nothing butts | D4 |
| DF.13 | 20 µm at most | A tap grown in octagon steps reaches up to 21.65 µm off the axes, 8 % loose | Holds: placement refuses a row too far from its taps, and the tap distance checks it, both stricter | D4 |
| PL.6 | No 90° bend on COMP | A bend within 0.1 µm of the COMP's edge | Holds: a gate's one bend is at its head | D4 |
| NP.3a, PP.3a | 0.16 µm | An implant of a butted junction, dropped from the check whole | NP.3a holds; PP.3a holds within a cell, and between cells placed side by side unspaced depends on placement | D4 |
| NP.3c.I, NP.3c.II | 0.16, 0.08 µm | As NP.3a | Holds within a cell; between cells placed side by side, depends | D4 |
| PP.3c.I, PP.3c.II | 0.08, 0.16 µm | As NP.3a; and, for II, PPlus wholly outside the n-well near an n-tap inside it | As NP.3c | D4 |
| NP.5d.I, PP.5d.II | 0.16 µm | The case chosen by the COMP's edge, not the implant's: an implant within 0.43 µm of the n-well held to 0.02 | Holds: every tap's implant reaches 0.16 µm past it | D4 |
| SB.5a | 0.3 µm | A SAB's space to a neighbouring resistor's head (poly under any SAB counts as related) | Holds within a row; between cells, depends | D4 |
| SB.9 | 0.22 µm | A SAB narrower than the resistor's Poly2; a zero extension (`.polygons()` drops it) | Holds: SAB 0.28 µm past the Poly2 on both sides | D4 |
| CO.2b | 0.28 µm, arrays of 4 × 4 or more | A 4 × 4 block joined to a narrow row of contacts | Holds: no contact array is 4 × 4 but a tap's of four rows of contacts or more, which keeps 0.28 µm, its neighbours' contacts 0.50 µm away (decisions/rows.md, "A tap row draws as many rows of contacts as it states, ...") | D4 |
| Vn.2b | 0.36 µm, arrays of 4 × 4 or more | As CO.2b, and diagonal spaces in staggered arrays | A wire about 2.2 µm wide makes a 4 × 4 array, whose neighbour's cuts are kept 0.26 µm away; none today | D4 |
| MT.2b | 0.6 µm to MetalTop wider than 10 µm both ways | A plate with any edge under 10 µm, a stub or a jog, held to 0.46 | Holds: Ledare judges "wide" by each rectangle, and keeps 0.6 | D4 |
| PRES.4 | 0.6 µm | A PRES to an HRES, or to other SAB-covered Poly2 | Holds within a row of one class; between cells, depends; no block draws a PRES | D4 |
| PRES.6 | 0.28 µm | A SAB narrower than a PRES's Poly2 | Holds | D4 |
| PRES.9a | RES_MK over the body | A PRES without RES_MK (resistors are found by it) | Holds; LVS needs it | D4 |
| HRES.5 | 0.3 µm | As PRES.4; and unrelated Poly2 inside RESISTOR | As PRES.4 | D4 |
| HRES.9 | 0.28 µm | A SAB narrower than an HRES's Poly2 on both sides | Holds | D4 |
| HRES.12a | RES_MK over the body | As PRES.9a | Holds; LVS needs it | D4 |
| MIMTM.10a, MIMTM.10b | No Via3 on the bottom plate, which only Via4 reaches | Via3 under the Metal4 bottom plate outside the FuseTop's footprint | Holds: a bottom plate is reached by Via4 alone | D4 |

What every spacing rule on both PDKs depends on: a block that places or draws at
coordinates that it picks (`Devices.move`, `Instance.place`, `Layout.add`,
`wire`, `via`, `route`, `substrate_tap`) is spaced by DRC alone, and
`Layout.side_by_side` keeps only the descriptor's rules between two cells that
don't abut, which hold no implant's space to the other type's COMP.

### What else SkyWater's list names

errors.csv names 244 checks, 597 lines, by a name that no periphery rule has.
Most are the same rules under another form (li.1 for the manual's li.1.-,
difftap.14 to 24 for hvdifftap's, x.12a and x.12b), or of the core (difftap.c\*,
poly.c\*, licon.c\*), the pads (pad.\*, cupad.\*), the scribe and the fill
(fomdmy.\*), or the masks that SkyWater derives (cfom, cnwm, cp1m, ... crpm),
none of which a block draws. Two families and two checks describe rules that no
periphery rule has: metblk.\* (a metal block layer's spacings), chipint.\*, and
x.18a and x.18b, capm and cap2m to moduleCutAREA, which the periphery's x.18,
redundant vias, isn't. None applies to what Ledare draws.

### The decks' bugs

What the reading found in the decks, besides what they don't code. None is
Ledare's to patch ([Decisions](#decisions), 9); the package's deck checks what
they miss, and a fixture of it shows each.

**Magic's sky130A.tech:**

- **licon.16's check can never fire.** `tap_with_licon`, in cifoutput's
  `style drc`, starts its `bloat-all` from the tap types' aliases, which include
  the taps themselves (`*psd` is psd and psc), and `bloat-all` paints its start,
  so every tap counts as contacted and `tap_missing_licon` is always empty. It
  should start from the tap contacts, as `nwell_with_tap` does.
- **`pfetexpand` and `mvpfetexpand` are used and never defined**, so
  `and-not pfetexpand` removes nothing, and p+ diffusion outside an n-well is
  read as a p-tap (difftap.8).
- **Two precision resistors are held 0.21 µm apart, citing poly.2**, where
  poly.9 says 0.48 and the PDK's own generator draws 0.48.
- **difftap.6 and difftap.7 at 0.125 µm**, where the manual and errors.csv say
  0.13, of the opposite type alone, with messages that cite psd.5a and nsd.5a.
- **Pins read as metal**: the pin layers (LIPIN, MET1PIN, ...) are read into the
  drawing layer, so a stray pin can hide a width or space error.
- **No grid check**: a vertex off the grid is snapped as the GDS is read, with a
  warning, not an error.
- **Cuts merged into contact areas**: a cut's size, its squareness, and spaces
  and enclosures inside a 2 by 2 array or larger, are unseen; no met4 enclosure
  of via4 is checked at all (via4.4), and the MiM's via3 space rule can never
  fire, as reading merges every gap that it would flag.
- **Messages that name another rule**: "(via2.4a - via2.4)" for via2.5; "(P+
  poly.1a)" for rpm.1b; "(poly.11)" holds poly.10 too; "(capm.11)", at 1.34 µm,
  holds capm.2b; "(nwell.5a, 7)" for nwell.5 and 6; "NSDM/PSDM width
  (diff/tap.5)" for a tap's width between two diffusions; a tap's area labelled
  nsd.10b and psd.10b.
- capm.7's and cap2m.7's messages lack their closing quote: harmless, as the
  tokenizer ends a string at its line's end, and the next rule is read.

**KLayout's sky130A_mr.drc:**

- **Its angle checks select corners, not edges**: `with_angle` on a polygon
  layer picks corners by their angle, so an edge off 45° whose corners are all
  45° or wider passes, on nwell, the implants, NPC and RPM (x.2, x.3a), and
  66/13 has no angle check; li is checked at 45° where x.2 asks 90°.
- **Its enclosures don't report what sticks out**: capm.3 and capm.4 miss capm
  past its met3 and via3 across capm's edge, as `enclosing` reports only the
  inside, and nothing checks `capm.not(m3)`.
- **No grid check on capm**, 66/13 or the pins.
- **Huge metal**: m1.3ab and m2.3ab miss two features that are both attached to
  huge metal, as the U between two stubs, which Magic's halo catches; m1.7 and
  m2.7 measure a hole whole, not the empty area around an island in it
  (errors.csv's met1HoleEmpty).
- **capm.11 at 0.5 µm**, where Magic has 1.34; the decks disagree, and the
  periphery rules give capm no figure.
- **Names**: its nsdm.1 and psdm.1 are the spacings (the manual's n/psd.2) and
  nsdm.2 and psdm.2 the widths; "licon.6" is the core's NPC enclosure
  (areaid:ce), as verification.md notes; "poly.3" is the core's poly space;
  "li.7" and "li.8" are li.c2 and li.c1; "MR_licon.SP.1" is licon.2; via2.5's
  message says met3 and checks met2; "791_m1.4" is m1.4's enclosure.
- **Code that does nothing**: m1.4a_a is `in_cell6_m1.not(m1)`, met1 less met1;
  every `if backend_flow = AL` is an assignment, always true, the flow meant.

**GF180MCU's deck:**

- **DF.13's reach is 8 % loose**: the tap is grown in octagon steps, so a PCOMP
  up to 21.65 µm off the axes passes.
- **NP.5d.I and PP.5d.II choose their case by the COMP's edge** where the rule
  says the implant's.
- **`.polygons()` without enlargement drops errors at zero distance**, as SB.9's
  zero extension, which PRES.6 and HRES.9 catch.
- **MT.2b's "wide" is every edge at least 10.005 µm**, so a large plate with a
  stub gets 0.46 µm.
- **NW.1b and NW.6 take any RES_MK that straddles an n-well's edge for an n-well
  resistor.**
- **Dead or broken code**: `via.rb`'s unused `via_rule_3` passes its index the
  wrong way and would raise if called; `helper.rb`'s fallback for KLayout before
  0.28.4 uses an undefined `conn_val`; NP.3e checks NP.3d's region;
  `nplus.rb:144` logs "PP.5b" for NP.5b.
- **The manual's own slips**: DE.3 (c) and (d) contradict each other; the Metaln
  table says n = 1 to 5, where on five metals Metal5 meets the MetalTop rules;
  LRES.8's unit reads "mA/m".

## The package

### What it is

**A package at `third_party/drc/` that depends on no circuit or framework
package**: the pinned PDKs (`@sky130`, `@gf180mcu`), KLayout and Magic from
`third_party/`, and gdstk for its tests. `ledare` depends on it, and it depends
on none of `ledare`, `blocks` or `framework_tests`.

**Nothing in it names Ledare**, as the user asked: its code, its BUILD files,
its ledgers, its documents and its comments name the PDKs, the tools and kinds
of check (LVS, a simulation), never a user of the package, so that it reads the
same to anyone who runs it. A test of its own,
`//third_party/drc:independence_test`, fails on any of its files that contains
"ledare" in any case (the test builds the word, so as not to contain it). Its
files reach the test through a filegroup in each of its BUILD files, so a BUILD
file without one escapes it. Its targets are public, so that its BUILD files
name no user.

**Visibility keeps the dependencies one way**, as the user agreed: "I think it's
ok to restrict Ledare's visibility, it's good to enforce the dependency
directions". `ledare`'s packages, public today, take a package group,
`//ledare:users`, as their default visibility, and its .bzl files the same list
as their load visibility, as `blocks` does with `//blocks:users` (users.bzl):
`ledare` itself, `blocks`, `framework_tests`, `tools/format` (which names a
target of the pictures' formatting) and `scratch`. `third_party/drc` isn't among
them, so a dependency of the package's on Ledare fails to build. `blocks` and
`framework_tests` keep it out already: the blocks' targets are visible to their
users alone, and the framework's tests to none. Its docs and its decisions are
its own, in `third_party/drc/README.md` and `third_party/drc/docs/`, each with
its reason in its own terms, even where Ledare's needs prompted it, as they did
the ledger's place outside DRC's action below: Ledare's entries may cite the
package's, and the package's cite none of Ledare's.

What it does, for a GDS with one top cell and a PDK's name:

- runs every configured geometric deck: the pinned PDK's KLayout deck and the
  package's own on sky130A, including Table Ig antennas
  ([Its decks](#its-decks));
- writes its report, a binary proto of `third_party/drc/report.proto`: each deck
  that ran with its switches, every rule that each checked, violated or not, and
  each violation with its places, by the name that its deck's output gives it,
  the PDK's rule ID in the package's own deck;
- reads the GDS and nothing else of its user's: a rule that depends on a net's
  voltage or a device's class is its user's to hold
  ([Beyond geometry](#beyond-geometry)).

A program, `//third_party/drc:check`, and a library that Ledare's DRC action
calls. DRC's runners move into it from `ledare/layout/eda.py` (`drc`,
`klayout_drc`, `antenna`, `pdk_drc`), with their tests, and the decks' settings,
now `Verification`'s `magic_drc`, `klayout_drc` and `magic_antenna` in Ledare's
descriptor, move into the package's configuration of each PDK,
`third_party/drc/<pdk>/decks.txtpb`, which names the PDK's magicrc that it runs
Magic with. `Verification`'s `magicrc` and `netgen_setup` stay Ledare's, for
extraction and LVS, which Magic and netgen do from the same `tools/`.

**The ledger is no input of the package's check.** A violation is named by its
deck's output, and a reader that wants the ledger's entry looks the name up, so
that an edit of the ledger reruns its test, its document and its readers alone,
where an ID of the ledger's in each report would rerun every layout's check with
each edit. That is the package's reason, in its docs; Ledare's verification.md
asks the same ("A report is in a file that only its readers load"), and Ledare's
readers of the ledger, its test and pdk_rules.md's index, look names up. The
decks' configuration and the package's own decks are the check's inputs, as the
descriptor's `Verification` is DRC's today.

### Its ledger

**Every rule that a PDK publishes, each with how much the package's decks check
of it and, for what they don't, why**, `third_party/drc/<pdk>/rules.txtpb`, a
message of `third_party/drc/rules.proto`, complete, as the user asked
([Decisions](#decisions), 11). Its sources are every document of the PDK's that
states a rule, pinned as pdk_rules.md pins them: on SKY130,
google/skywater-pdk's docs/rules/ (the periphery rules, errors.csv, the criteria
page and its tables, device-details/, rcx.rst, hv.rst and antenna.rst) and
docs/known_issues.rst; on GF180MCU, the design manual's tables and its
drm\_\*.rst. A rule of a table is an entry by its ID; one in prose, as a device
detail's range or a criterion, by its source and its place, as pdk_rules.md's
index names them ("5.3 item 5"), with its words. This proposal's reading is its
first content, and D2 reads the rest ([Decisions](#decisions), 4). It says what
the package checks of any GDS of the PDK, so it names no user of the package and
no check of a user's: a user that holds a rule itself says so in its own files,
by the rule's ID, as Ledare does ([How Ledare uses it](#how-ledare-uses-it)). An
entry gives:

- **its coverage**, by every deck that the package runs, together:
  - `full`: they check every case that the rule's words cover, at its figure or
    stricter;
  - `partial`: they check some of its cases, or a looser figure, and the entry
    says in words what they miss;
    - `none`: no deck reads it;
  - `not_applicable`: no GDS of the PDK's variant can break it: a copper-only
    rule on sky130A's aluminium back end, a figure that the manual gives as N/A
    in this flow;
- **where it is checked**, for `full` and `partial`: each deck's output by the
  name that its report gives, a KLayout category, a Magic message as its tech
  file has it, or an output of the package's own deck, which is the rule's ID;
  and the fixtures of each;
- **why not**, for each case that `partial` or `none` leaves, under a name of
  its own, by which a user's answer names it
  ([What it leaves to its users](#what-it-leaves-to-its-users)), one reason of a
  fixed list, and in words what it leaves:
  - `not_geometric`: it needs what a layout doesn't hold, named: a current, a
    temperature, a lifetime (GF's current densities, PL.10, PRES.8 and HRES.11);
  - `needs_annotations`: a layout shows it only given what the GDS doesn't
    carry, a net's voltage or a device's intended class, which the package
    doesn't take, so that its user holds it
    ([Beyond geometry](#beyond-geometry));
  - `whole_chip`: it needs the whole chip: density windows, pads, the seal ring,
    the frame;
  - `flagged`: the PDK marks it as checked by no DRC deck, its flag quoted (NC,
    A, RR, a guideline);
  - `other_check`: another kind of check holds it, named by its kind, as LVS or
    ERC (GF's DF.15a and DF.15b);
  - `no_figure`: its figure or its list isn't published (poly.X.1's list, spec
    001-02735);
  - `not_coded`: a layout can show it and no deck codes it yet, as x.22's
    floating conductors, which a deck could find as a net that reaches no device
    and no pin;
- **what it needs**: the layers, by the PDK's name and by GDS layer and
  datatype, the areas and the device classes, by the PDK's names, that a layout
  must have for the rule to apply, so that a reader can find every rule that a
  layer brings in, and a user can tell which rules a layer or a device that it
  doesn't draw leaves out.

The ledger's test, `//third_party/drc/<pdk>:rules_test`, fails:

1. on a rule that no entry answers: an ID of the manual's tables, a name of
   SkyWater's errors.csv, a line that a sweep of the sources matches
   ("guideline", "recommend", "avoid", "should") and that isn't answered as no
   rule, with why, or a file of a source that no entry cites and that isn't
   listed as read without rules; so that every rule is read, and a rule or a
   section that a PDK update adds fails until it is. The parsers, the pins and
   the sweep are the package's, moved from pdk_rules.md's step 1 and its checks
   1 and 6, which reads them from the package ([Decisions](#decisions), 4).
   Until D2 has read every rule, the test takes a list of the IDs not yet read,
   which may only shrink; D2 empties it before Ledare's coverage test lands, and
   the list goes with it;
2. on an output that doesn't resolve: a KLayout category that the deck doesn't
   list when it runs, a Magic message in no rule of a variant that `drc(full)`
   runs, so that a PDK update that drops or renames a rule fails;
3. on a deck file that isn't the one read, by its SHA-256, so that a PDK update
   that changes a deck fails until its diff is read against the entries and the
   hash moved, as pdk_rules.md's check 3 pins the manuals;
4. on an output of the package's own deck without its two fixtures
   ([Its tests](#its-tests));
5. on an entry without what its coverage asks: where, for `full` and `partial`;
   what the decks miss, for `partial`; a reason for each case, for `partial` and
   `none`.

What it can't check is that a `full` entry's code checks the whole rule: that is
the reading's, until a fixture confirms it (step D5).

### Its coverage document

**`third_party/drc/<pdk>/coverage.md`, written from the ledger by
`//third_party/drc:coverage`, with a test that the checked-in file is what it
writes**, so that the document can't drift from the ledger: an edit of either
alone fails. It opens with the counts; then the rules, grouped by coverage and,
within `partial` and `none`, by reason, each with its words, where its decks
check it and what they miss, whether its fixtures confirm that or it is the
reading's word, a rule whose cases have different reasons under each; and, until
D2 has read every rule, those not yet read, by the section that holds them. It
is the package's answer to "what does this check, and what not, and why", for
anyone who runs it.

What sky130A's would say of the periphery rules' 601 entries, by this reading,
before the package's own deck codes a rule and before D2 reads the rest:

| Coverage | Entries |
| -- | -- |
| `full` | 121 |
| `partial` | 25 |
| `none` | 115 |
| `not_applicable` | 68: 59 copper-only, 9 N/A in this flow |
| Not yet read | 272, of the tables of the layers that Ledare doesn't draw |

Of the first three, 161 are the rules that apply to what Ledare draws (112, 21
and 28), as the appendices give them; the other 100 need a layer, an area or a
device that Ledare doesn't draw, and their verdicts are the same reading's, not
followed up as the 161's were, since none bears on a layout of Ledare's today,
which D2 does as it reads the rest. D1 moves licon.9 and the rest of its rules
from `partial` and `none` to `full`. GF180MCU's would give, of the 216 rules of
the tables that this reading read, 168 `full`, 29 `partial` and 19 `none`, and
the tables of the layers that Ledare doesn't draw not yet read, by the count
that D2's parser gives.

### What it leaves to its users

**The package presents its data and decides nothing of a user's coverage**, as
the user decided: "It's enough for drc/ to present the data in a clear format.
Completeness might be subtly different things for different users". The ledger,
a proto that a user's code reads, gives each rule what a user needs to decide
it: its coverage, its cases and their reasons by name, what it needs, its source
and its words; and coverage.md shows the same to a reader. Whether a case whose
reason is `needs_annotations` is held, a `partial` rule's rest is held by a
check of the user's, or a rule is excepted for a device that the user never
draws, is the user's to say and to test, in its own files, by the ledger's rule
IDs and case names. Ledare's are pdk_rules.md's index and its test
([How Ledare uses it](#how-ledare-uses-it)).

### Its decks

**A KLayout deck of the package's own per PDK,
`third_party/drc/<pdk>/own.drc`**, in the language that the PDKs' KLayout decks
use, for what the PDK's decks miss, and in time for what only Magic's DRC checks
([Decisions](#decisions), 2, 6). Each rule names the PDK's rule, its words and
its figure beside its code, and outputs under the PDK's rule ID with a
description that says whose code it is:

```
# licon.9, "Spacing, no overlap, between poly_licon and psdm", 0.110 um
# (periphery rules, p034-licon_dotdash.csv), of poly licons outside RPM,
# as SkyWater's checks read it (errors.csv r746, r747: polyLicon1OutRpm).
poly_licon = (licon & poly).not(rpm)
poly_licon.separation(psdm, 0.11.um, euclidian).output(
  "licon.9", "licon.9, the package's coding: poly licon to PSDM < 0.11 um")
(poly_licon & psdm).output(
  "licon.9", "licon.9, the package's coding: poly licon under PSDM")
```

- **Its figures are the PDK's**, by rule. Where the PDK gives none, the
  package's own figure, with its basis, named as not the PDK's in the output's
  description and in the ledger's entry, a rule of the package's docs, which
  pdk_rules.md's "Where a PDK gives no figure" agrees with. capm.6's is the
  criteria page's 20 (MiM_AR, pdk_rules.md's G25); capm.12's, which this reading
  found none for, is looked for first, and its entry is `none`, for `no_figure`,
  if none is found.
- **What a PDK's deck checks in part, it codes in part**: the case or the figure
  that the PDK's decks miss, so that a violation is reported once
  ([Decisions](#decisions), 6).
- **What it costs**: the PDK's KLayout deck took half a second for a block
  (verification.md); the package's holds fewer rules. Adding it reruns every
  sky130A layout's DRC action once, and each edit of it reruns them again.

### Its tests

**Two fixtures per rule of its own deck, GDS that its tests write with gdstk**:
one that breaks the rule, by a little, which its deck must report under the
rule's name and the PDK's decks must not, so that a rule that a PDK's deck turns
out to check is that deck's and isn't coded twice; and one that meets it at its
figure, which every deck must pass ([Decisions](#decisions), 5). The fixtures
are the package's own, drawn without Ledare's API, as the package can't depend
on Ledare; GF180MCU's KLayout deck has the same kind, a GDS and its expected
report per rule deck (`testing/unit`). Later (D5), each rule that the ledger
says a PDK's deck checks gets the same two, so that no claim of a deck stands
untested; a rule whose fixture a deck misses moves to the package's own deck.

### How Ledare uses it

- **DRC's action calls the package**, and writes Ledare's DRC report from the
  package's, so that DRC's test, `known_violations` and the sign-off table stay
  as they are: a violation of the package's deck is a rule of `drc` as any
  deck's, and a block that lists it is unfinished. `DeckRules` names the
  package's own deck, which now answers SKY130's antenna hazard under Table Ig's
  category names.
- **pdk_rules.md's index answers, rule by rule, what the package's decks don't
  check in full**: beside its rows of the flagged rules and the guidelines, in
  their four parts, a row for each rule of the ledger that is neither `full` nor
  `not_applicable`, answering each case that the decks leave, by the index's own
  answers ([Decisions](#decisions), 4):
  - its check part: a check of Ledare's, `has`, by its key of `CHECKS`
    (ledare/listing.bzl) where it has one, as `Layout.finish` holds x.22's
    floating conductors and the electromigration test the current densities that
    it holds; or a later step, `not_yet`, as for each rule that the package's
    deck will code (D3, D4, D9, D10) and that Ledare's drawing holds meanwhile;
  - or a whole row's answer, a named exception with why: the chip's (density,
    pads, the seal ring), as Ledare's layouts are blocks; not applying, for a
    layer, an area or a device class that the descriptor doesn't have, each
    named by its name and by GDS layer and datatype (`hvi`, deep n-well, the RF
    FETs, the other res_high_po widths), which the ledger's needs have named
    since D11; or unchecked, with why, as a guideline whose outcome is "not
    possible".
- **The index's test is Ledare's coverage test**: it fails on a rule of the
  ledger, neither `full` nor `not_applicable`, that has a case no row answers;
  on a check part that the package's decks have come to hold in full; and, as it
  does now, on a row of not applying whose layers or classes the descriptor has,
  so that no exception hides what Ledare draws. What it counts as complete is
  Ledare's: a case whose reason is `needs_annotations` counts as unheld by the
  package, which takes no annotations, so that Ledare holds it by a check of its
  own or names the step of pdk_rules.md that will. It reads the ledger's proto,
  by its rule IDs and case names, and the index's completeness of rule IDs is
  the package's.

### Beyond geometry

**The package checks what a GDS's geometry shows; what needs more than the GDS
carries is Ledare's** ([Decisions](#decisions), 3, as the user revised it on
2026-11-04). The geometry includes the connectivity that a deck rebuilds from
the GDS, as the PDKs' decks do for their antenna rules: KLayout's engine, at the
version pinned, has nets (`connect`, which GF180MCU's deck uses 179 times),
same-net and other-net spacing (`props_eq`, `props_ne`) and antenna ratios. So
an antenna ratio, and a space between the shapes of two nets, are the package's.
What the GDS doesn't carry is Ledare's, a step of pdk_rules.md: a net's voltage,
which Ledare's specs' DC states and activities give; a device's class, which its
circuits name; a simulation, an extraction or a block's statement. Two kinds of
rule that the decision had put in the package, given per-net annotations, are
Ledare's by it: a space that depends on the voltage between two nets, and a
device's W and L against its class's table. Of these, what Ledare draws today
reaches W and L alone: res_high_po's allowed widths, and the W and L of the FET
classes whose bins the package's own deck doesn't read, which pdk_rules.md's G27
takes; the rest are of layers and devices that the index answers absent, and
become Ledare's when it draws them. What the package built of poly.X.1, the
models' bins of rectangular gates, stays: a gate's layers (lvtn, hvtp, hvi) tell
its class, and a GDS shows its bins. res_high_po's allowed widths are another
case: its strips of every width are drawn on the same layers, so the GDS doesn't
tell which class a strip is meant to be, and only the circuit's class, 0p35 for
Ledare's `poly_high`, says which width it must have; the package holds the drawn
width of rpm.1b (D3), and G27 each resistor's width against its class.

The electromigration test, the voltages at DC states and in activities, and the
matching test read Ledare's simulations, its specs' DC states and activities,
and its sign-off answers and estimates, and stay Ledare's: moving them, or the
rules above, would need a format of currents, voltages or classes that only
Ledare would write. So do the invariants that `Layout.finish` holds on Ledare's
own nets, shorts, opens and floating conductors: the ledger has x.22 as `none`,
`not_coded`, and pdk_rules.md's index answers it by `Layout.finish`.

### What it respects, and what it revisits

It revises four recorded decisions, each in the step that builds it:

- **decisions.md, "Ledare's reusable framework logic and tools live in
  `ledare`"**: DRC's runners move out of `ledare` into the package, a tool that
  Ledare uses, as Magic and KLayout are, beside `ledare`, not in it. The entry
  gains the package, and `ledare`'s visibility, `//ledare:users`, which keeps
  the package from depending on it, in D1.
- **verification.md, "The PDK's descriptor names its DRC decks: KLayout's for
  GF180MCU, Magic's and KLayout's, and Magic's antenna check, for SKY130."** The
  decks move into the package's configuration, so its title becomes the
  package's, and with it what reads the descriptor's decks: `DeckRules`, whose
  enum names `Verification.magic_drc` and its siblings (pdk.proto), and
  `DescriptorTest`, which fails a hazard's answer by "a deck that it doesn't
  run", in D1. The entry's "SKY130's signoff deck is Magic's" becomes open_pdks'
  deck, SkyWater's being Calibre's; its "so only the descriptor's rule ... keeps
  it", of licon.15, the package's deck's; and its rejection of "checking the
  implant rules in Python over the layout tests' layouts (they would be Ledare's
  reading of the rules, and blocks' layouts would go unchecked)" stands
  answered, as the package checks every block's layout, as DRC does, and its
  rules are its reading, said to be, of rules that no deck of the PDK's reads at
  all, each confirmed by its fixtures.
- **pdks_and_tools.md, "Every PDK answers every hazard of `Signoff`: ..."**,
  which rejected "a deck of Ledare's own per PDK for the rules that the PDK's
  decks don't code (the same rule written once per PDK, and the nets rebuilt
  from the GDS that Ledare's cells and circuits already have)". The package's
  rules are each one PDK's, written once for it either way; but those of its
  rules that read nets ([Beyond geometry](#beyond-geometry)) rebuild them from
  the GDS, which the entry turned away. It did so for hazards, whose checks of
  Ledare's read Ledare's nets alike on every PDK, and that stands: the package
  answers no hazard, and Ledare's invariants on its nets stay Ledare's. A PDK's
  rule that needs only the connectivity that the GDS shows is the package's,
  read as a deck reads it, in the step that codes one; one that needs a net's
  voltage or a device's class is Ledare's (decision 3).
- **pdks_and_tools.md, "A deck's answer is checked on every PDK by a fixture
  that breaks the hazard, ..."**, which rejected "a fixture per named rule (24
  for GF180MCU's antennas, each a layer and a kind of gate, for what a rename or
  a dropped rule fails already)". The package's own deck is apart from it, as
  that deck has no tests but its fixtures. D5 gives each rule that a PDK's deck
  is relied on for two fixtures, close to what the entry rejected, for another
  reason: the entry's fixtures show that a hazard is caught, which one fixture
  shows and a rename fails anyway; D5's show that the deck codes the rule
  rightly, which only a fixture of that rule shows: Magic's licon.16 can never
  fire, and a fixture of it fails. The entry gains that, in D5, and its hazards'
  fixtures stay as they are.

And respects:

- **decisions.md, "Tools and PDKs are pinned and hermetic"**: the package uses
  the same pins.
- **verification.md, "A report is in a file that only its readers load"**: the
  ledger is no input of the package's check, and so of DRC's
  ([What it is](#what-it-is)).
- **pdks_and_tools.md, "DRC, LVS and extraction depend on a PDK's files, not on
  Ledare's copies of its models"**: the package reads the PDK's files and
  patches none.
- **decisions.md, "Ledare never presents a figure that it chose as the PDK's"**:
  the package's figures are the PDK's, by rule; one that isn't says so in its
  output, as capm's by the decks' reading ([Decisions](#decisions), 10).
- **decisions.md, "Every layout is checked by signoff DRC and LVS"**: the
  package is DRC.
- **pdk_rules.md's decisions 1 to 3**, which [Decisions](#decisions), 4 would
  amend.

When Magic's DRC retires (D6), verification.md's "DRC in Magic is the
`drc(full)` deck, counted by error area", "Magic's DRC keeps drawn layers its
rules need as mask hints" and "Magic is patched to keep a cell's own mask hints
beside its subcells" retire with it, and the patch with them; the antenna check
then read the GDS without mask hints. D10 retires that check and uses the
package's own KLayout deck for Table Ig.

## When Ledare draws more

The rules that pdk_rules.md's index answers as not applying today, because
Ledare doesn't draw what they need, grouped by what would bring them in. When a
descriptor adds a layer or a device class, the index's test fails on each row
that names it, as the user described: "if that device type is added, and the
relevant exceptions are removed from that list, the coverage is now complete".
The step that adds it answers each of those rules again: by the package's decks,
coding what they miss in the package's deck, by a check of Ledare's, or by
another exception with why, until the test passes and the coverage is complete
again ([How Ledare uses it](#how-ledare-uses-it)).

**SKY130**, of the periphery rules (entries):

| When Ledare adds | Rules that start to apply |
| -- | -- |
| 5 V devices, g5v0d10v5, which the descriptor declares as `thick_oxide` and doesn't draw (an `hvi` layer) | hvi.\* (5), hvnwell.\* (4), hvdifftap.\* (15), hvntm.\* (11), hvpoly.\* (2), hv.\* (19); poly.13 and poly.14; the 5 V parts of difftap and licon |
| Low- or high-Vt devices (lvtn, hvtp) | lvtn.\* (10), hvtp.\* (6), hvtr.\* (3), poly.1b |
| Deep n-well, an isolated p-well | dnwell.\* (10), pwbm.\* (5), pwdem.\* (6), nwell.5 to nwell.7, x.29 |
| Drain-extended devices | denmos.\* (15), depmos.\* (14), extd.\* (8) |
| UHVI or VHVI areas | uhvi.\* (10), vhvi.\* (14), nwell.5a, nwell.5b, x.2c |
| res_high_po at its other widths, or res_xhigh_po | rpm.1c to 1f, rpm.1h to 1k, and errors.csv's urpm.\* |
| The generic poly resistor, an li resistor, a p-well resistor | poly.3 and poly.9 as "poly resistor" alone, li.7, pwres.\* (12) |
| Butted taps (pdk_rules.md's G3) | difftap.4 to difftap.7 and n/psd.6, which apply today but hold only because nothing butts |
| Varactors, VPP capacitors, inductors, photodiodes, fuses, RF diodes | varac.\* (8) with licon.10 and licon.19, vpp.\* (18), indm.\* (4), photo.\* (11), mf.\* (24), rfdiode.\* (3) |
| Standard cells, SRAM, test structures (areaid.sc, areaid.ce, areaid.mt) | the rules of those areas, as licon.11a to 11d, difftap.2a and 2b, the core's c rules, via.1b to via3.1a |
| Other implants and marks (ncm, tunm, ulvt, nsm) | ncm.\* (11), tunm.\* (8), ulvt.\* (3), nsm.\* (5) |
| A pad, a redistribution layer, a seal ring | pad.\* (2), rdl.\* (6), the seal ring's parts of ct.3, via.3, via2.3 and via4.3: the chip's |
| A copper back end | the 59 copper-only rules (CU) |

**GF180MCU**, of the design manual's tables:

| When Ledare adds | Rules that start to apply |
| -- | -- |
| 5 or 6 V devices, nfet_06v0 and pfet_06v0, which the descriptor declares and doesn't draw (DUALGATE) | DV.\*, and every rule's `_MV` part |
| DNWELL, LVPWELL | DN.\*, LPW.\*, and NW.2 and the implants' rules inside them |
| LRES, the n+ poly resistor; the Nwell and COMP resistors | LRES.\*, NW.1b and NW.6's resistor parts, the COMP resistor's |
| MOSCAP, BJTs, LDMOS, native-Vt NMOS | their tables (MOS_CAP_MK, DRC_BJT, 43 and 44's LDNMOS and LDPMOS, 36's native Vt) |
| Butted taps | DF.11's butting edges and NP.3 and PP.3's butted junctions, whose cases the deck misses |
| eFuse, OTP, YMTP, Schottky, EE, SRAM, ESD | their tables (10.10 to 10.15, 11, 14.4): most are pdk_rules.md's index's, the chip's or of no block |
| Pads, CUP, bumps, guard ring and slot marks, dummy fill | the chip's |

## The rows answered unchecked

On main 481b901e, Ledare's index answered 149 sky130A rows and 189 gf180mcuD
rows `unchecked` (147 and 137 cases of the ledger, 2 and 52 rows of published
guidance): "No Ledare check holds this ...", "No Ledare check closes this
package case: ...", "... published guideline: unchecked_geometry: ...". The
proposals' status counts the rows that name a step, and so counted none of them.
This revision sorted each, by a script over the index and the two ledgers, and
re-answered it in its row alone, where the classes below say. It checked each
claim that Ledare doesn't draw a layer or a device against the pinned
descriptors and libraries: the pinned sky130_fd_pr has RF FETs, RF ESD diodes
and an HVT varactor, and gf180mcu_fd_pr has BJTs, an eFuse and the models of
every resistor of its truth table, so that an exception names what the
descriptor doesn't have, never what the PDK doesn't. It checked each claim that
nothing can show a rule against the pinned source that the claim rests on, as
the C list below names each.

- **G**, geometric, on layers or devices that Ledare draws: a step of the
  package's, D9 or D10 ([Steps](#steps)), or a step of pdk_rules.md's that D7
  took over and that names the rule already (G1's PL.3b on compound COMP, G14's
  SH.3, SH.4 and SH.6 to SH.9, G26's DCF.8b and DCF.11b).
- **L**, needing what the GDS doesn't carry, a net's voltage, a device's class,
  a simulation, an extraction or a block's statement: a step of pdk_rules.md, by
  decision 3 as revised, which lists them by step. One step is new there, G27:
  the PDK's extraction rules, the device recognition that a device's class
  implies, and a device's W and L by its class.
- **H**, held already by a check of Ledare's, which the row now names
  (`has_check`), or, for a row of guidance, in the four parts that the same
  rule's row of the inventory has: the voltage check holds the 5 V devices to
  their models' ranges, at or below hv.rst's failure points, the tap distance
  holds LU.3 and LU.4, and Ledare draws rectangles alone; pdk_rules.md lists
  each with its check.
- **C**, what no layout and none of Ledare's data can show: still unchecked, its
  reason saying so.
- **X**, the chip's, of another flow than sky130A's, or of a layer or a device
  that Ledare doesn't draw: `chip`; "Not applicable to this PDK variant"
  (`no_requirement`), as the index answers gf180mcuD's MIM option A; or `absent`
  with what it doesn't draw. The sorting revision used D11 where the ledger's
  needs did not name it yet.
- **S**, a section or a definition that other rows answer (`no_requirement`).

| Class | sky130A | gf180mcuD |
| -- | -: | -: |
| G: D9 | 8 | 17 |
| G: D10 | 15 | 13 |
| G: G1, G14, G26 | 0 | 10 |
| L: pdk_rules.md's steps | 30 | 49 |
| H: a check of Ledare's | 10 | 41 |
| C: unchecked, with why | 6 | 4 |
| X: the chip's | 2 | 16 |
| X: another flow's | 43 | 0 |
| X: absent | 0 | 2 |
| X: D11, then absent | 42 | 24 |
| S: answered by other rows | 0 | 3 |
| Left to work in flight | 0 | 10 |
| All | 156 | 189 |

The ten left alone are gf180mcuD's, of D4's and G13's work in flight, which
answers them: the guidance of 5.1's SH.5 (`drm_05_1.rst:34`), DMF.1
(`drm_05_2.rst:4`), DMF.6, DFM.7, DFM.8, DFM.11 (`:46`, `:53`, `:60`, `:81`) and
5.3's items 1 and 3 (`drm_05_3.rst:6`, `:10`), and the cases of DFM.2
(`drm_05_2.rst:11`) and 5.3's item 2 (`drm_05_3.rst:8`).

**What can't be checked (C)**, each still unchecked with its reason:

- sky130A's poly.X.1, the MRGA's list of W and L (spec 001-02735), beyond the
  models' bins that the package's deck reads. The MRGA isn't pinned, and it
  likely lists Ledare's own nfet_01v8 and pfet_01v8. The pinned errors.csv's 93
  poly.x.1 lines give no list: they flag an invalid nfet or pfet (r543, r544),
  an nhvnative outside the FGR (r545) and an invalid W/L of 13 other devices
  with "Please see MRGA" (r569 to r644), and name 77 RF FETs by cells whose
  names carry their W and L (`sky130rf_*`), which the descriptor doesn't have;
- sky130A's LDST and LDST5, a source or drain's outdiffusion past the isolation
  edge, which the criteria page gives among its junction depths
  (assumptions.rst, Table 3b), a property of the processed wafer, not a drawn
  dimension;
- sky130A's known_issues.rst, line 124, case and guidance: a recommendation of
  Magic beside Calibre to flows that use Calibre ("if you are required to use
  Calibre"), which Ledare's doesn't; it asks nothing of a layout;
- sky130A's verification.rst, lines 29 to 32: the designer's review by hand of
  what the decks can't check, a procedure, of which the index is Ledare's
  record;
- gf180mcuD's drm_02.rst, lines 8 and 14: GlobalFoundries' approval of a
  deviation from the rules, a waiver, and its acceptance of a tapeout, its
  procedures; DRC, which line 14 asks to pass, is the block's own check;
- gf180mcuD's drm_14_1.rst, line 7, case and guidance: hot carriers below 0 °C,
  which the manual refers to R-QR-MI-008, unpublished (the pinned manual names
  it in drm_14_1.rst alone), where the models don't age. The guidance row's four
  parts are 14.1.1's, its check "No" below 0 °C.

**What isn't Ledare's (X)**:

- the chip's, 2 on sky130A, areaid:ModuleCut's straddles (scribe.7) and a block
  among sky130_fd_sc_hd cells (foundry-provided.rst, line 103); 16 on gf180mcuD,
  the tapeout's submission (drm_06.rst, lines 4 to 8), pads and circuit under a
  pad (drm_09.rst, line 6; drm_09_3.rst, line 8, each with its guidance), a
  flip-chip alignment mark (drm_09_4_4.rst, line 4), the foundry's fill
  (drm_13.rst, line 20), burn-in (drm_14_1.rst, line 21), ESD (drm_14_4.rst,
  lines 4, 7 and 32, and the guidance of 4 and 7) and drm_16's 11.0, today's
  section 12;
- `absent`, 2 on gf180mcuD, whose ledger needs name Dualgate (55/0), which the
  descriptor's layout doesn't have: 7.6's "All 5V/6V device area should be
  covered by this layer" (`drm_07_07.rst:4`) and 14.3.4's opening on
  high-voltage circuits (`drm_14_3_4.rst:4`). The descriptor declares the 6 V
  devices as `thick_oxide` for simulation, and no layer draws them;
- another flow's, 43 on sky130A: the records of antenna tables Ia, Ib, Ic and
  Ie, whose flows aren't sky130A's ([Steps](#steps), 10);
- D11's 62 of the rows sorted, 58 cases and 4 rows of guidance, which it
  answered `absent`, but for the 2K and 3K HRS cases, which name G27
  ([Steps](#steps), 11).

The sort found the ledger's needs to leave out what some rules' words or tables
define, and two classifications to correct: hv.rst's very-high-voltage
requirements (lines 189 to 231) name the 5 V `g5v0d10v5` classes among their
needs beside the 16 V `g5v0d16v0` that their section is of, and the antenna
tables of the four other flows read as applying to sky130A. D11 corrected them
after D3 and D4, whose changes also edited the ledger. In the index, outside
these rows, gf180mcuD's cases of 10.6.1's NMOS and PMOS pairs
(`drm_10_6_1.rst:8`, `:15`) named G5, the passives' step, and now name
`matching`, as their guidance; its BJT pairs' case (`:24`) named G5 too; D11
answered it absent.

## Steps

All but D8 are built, each with the merge requests that its header names; D8 is
deferred. Each a merge request or a few, about 17 in all besides D7's, an
estimate: D5, the fixtures of the rules that the PDK's decks check, and D2's
reading of the rules that this proposal didn't read, are the least sure. D0 and
D1 are the narrow slice that bears on the end-to-end goal; the rest can wait for
it. D9 to D11, about six more, take the rows that Ledare's index had answered
unchecked; D11 follows D3 and D4.

00. **D0, fixes in Ledare that don't wait for the package** (built, commit
    2ce6a028c, commit 29c9802b7 and commit a6e3f2544: three merge requests, each
    measuring its cost first and updating the golden hashes that it changes):

    - the rows' PSDM kept 0.11 µm from every gate contact, its own row's and its
      neighbours', a rule of the descriptor's that `stacking._implants` reads
      (licon.9);
    - res_high_po's strips 0.48 µm apart (licon.2c, npc.5, poly.9;
      pdk_rules.md's G23, there for POLYRSPC), every sky130A resistor of more
      than one strip wider ([Decisions](#decisions), 7);
    - if decision 10 takes the decks' reading, other nets' conductors kept off a
      MiM's top plate's edges, by the lowering and by a block's own routes, as
      its met3 is (capm.10), and rc_lowpass's vss rerouted.

01. **D1, the package's skeleton and its first rules** (built: commit fb1238c04
    and commit b944e2ad1, with Ledare's visibility and its DRC through the
    package in commit 2433ca163 and commit ef56b36c8, and CLAUDE.md's guidance
    in commit beea6b369): `drc/`, its report, its runner, DRC's runners and the
    decks' settings moved from Ledare, Ledare's DRC calling it, and the entries
    that this revises
    ([What it respects, and what it revisits](#what-it-respects-and-what-it-revisits));
    its README, its docs and its independence test, and `ledare`'s visibility
    restricted to `//ledare:users` ([What it is](#what-it-is)); and, the user's
    to add, a row of CLAUDE.md's table for changes of the package, which came as
    its section "Before changing the DRC package"; its sky130A deck with 13 of
    the 15 rules that Ledare's layouts break or that a block's parameters or
    placement reach (licon.9, licon.2c, npc.5, poly.9, capm.10, capm.6, m1.3a,
    m2.3a, m3.3c, m4.5a, n/psd.7, n/psd.8, rpm.6), each with its two fixtures;
    the other two, capm.12 and poly.X.1, waited for a figure: poly.X.1 came in
    D3 (commit 4b792df84), by the pinned models' bins
    (third_party/drc/sky130A/sections/fet_bins.drc), and capm.12 in D9 (commit
    00cb875c1), at 900 um2. With it, a bound in Ledare's capacitor class on a
    MiM's aspect ratio, 20, which the drawing reads, so that a search can't
    reach what the deck would fail.

02. **D2, the ledger complete, its documents, and Ledare's coverage shown
    complete** (built: commit 1231f43ac, commit 7be0b9bd0 and commit f1125e651,
    with the pinned sources and the ledgers' completeness test in commit
    b90bf30ab, and the index's rows and test in commit ef4862937):

    - the ledger, its test and each PDK's `coverage.md`: the parsers, the pins
      and the sweep of every source, moved from pdk_rules.md's step 1 if it has
      landed, or written here for it to use; every rule that this reading read,
      with its coverage, its reasons and what it needs; the rest in the test's
      list of rules not yet read;
    - the rest read (one or two): SKY130's 272 periphery entries of the layers
      that Ledare doesn't draw, GF180MCU's tables of them, the prose rules of
      both, and the 100 that this reading read but didn't follow up, emptying
      the list;
    - once the list is empty, so that Ledare's coverage is shown complete
      against every rule: pdk_rules.md's index's rows for every rule that the
      ledger has as neither `full` nor `not_applicable`, with the `not_yet` rows
      that D3 and D4 answer, and its test as Ledare's coverage test.

03. **D3, the rest of SKY130's** (built, commit 4b792df84 and commit 9201457f6):
    the 33 other rules that no deck checks in full and that Ledare's drawing
    holds today, each with its fixtures, each with its index row's `not_yet`
    removed; poly.X.1, if the models' bins give a basis, as built for
    rectangular gates by their layers (a device's W and L by the class that its
    circuit names is pdk_rules.md's G27, by decision 3). x.22 stays `not_coded`
    in the ledger, which pdk_rules.md's index answers by `Layout.finish`.

04. **D4, GF180MCU's** (built, commit 459b8d310 and commit dc0b6c0e0): its own
    deck and guideline sections answer the remaining cases in the index, with
    tested geometry or a named partial remainder. No D4 `not_yet` answer
    remains.

05. **D5, a fixture for every rule that the ledger says a PDK's deck checks, of
    those that apply to what Ledare draws** (built, commit a7640186c, commit
    ce2e81023 and commit 834dfd3b0): the drawn-layer rules have breaking and
    meeting fixtures. The ledger's other `full` and `partial` rules get theirs
    when a step answers again the index's rows of not applying that held them
    ([Decisions](#decisions), 5).

06. **D6, Magic's DRC taken over on sky130A** (built, commit 585c40a3f): the 30
    rules that Magic alone checks in full, its share of the two that the decks
    check only together (x.2, licon.6), and its part of the 19 of the 21 checked
    in part that it holds a part of, coded in the package's deck, their fixtures
    passing; then Magic's `drc(full)` no longer run for sign-off, and the
    entries on its mask hints and their patch retired ([Decisions](#decisions),
    8).

07. **D7, pdk_rules.md's geometric later steps**, built: the checks of G1, G14,
    G24 and G26 in the package's decks (commit 4b792df84, commit 459b8d310,
    commit 2e2e11f62, commit 9e7995de2, commit 834dfd3b0); G23's drawing is D0's
    and its check D1's, and G25's check D1's. G16's of NDMY over a MIM's bottom
    plate, first named here, is no rule of the package's, as no published
    requirement asks for one; G16 holds it with the stated areas. G3's check and
    G16's read a block's statement, and are pdk_rules.md's, Ledare's
    ([Decisions](#decisions), 4, as revised on 2026-11-04).

08. **D8, the decks' bugs reported upstream**, deferred by the user on
    2026-11-04: "Also, let's defer D8 for now." ([Decisions](#decisions), 9).

09. **D9, the remaining geometric cases of what Ledare draws** (built, commit
    37a190a52 for gf180mcuD and commit 00cb875c1 for sky130A), from the rows
    that the index answered unchecked
    ([The rows answered unchecked](#the-rows-answered-unchecked)), each with its
    fixtures, each index row's `not_yet` removed as the package codes its case
    or shows a coded rule of a stricter figure to hold it:

    - SKY130's criteria page (assumptions.rst), dimensions that no deck's
      predicate holds at their figures and scopes: MINPWWID (line 49), MINFWR
      (77, its core taps and raw devices), SDM3 (78), NPNWLU (103), XNWESD (104)
      and XNWPTS (105); and capm.12 (`p036-capm_dotdash.csv:13`), a MiM's most
      area, at a figure of the package's, said to be its own: 900 um2, its
      reading of the pinned Magic MiM generator's 30 um W and L limits
      (`sky130A/libs.tech/magic/sky130A.tcl:1980-1991,2795-2804`);
    - GF180MCU's cases that its deck codes in part and no fixture tests, of
      compound, diagonal or jogged shapes: DF.6 (`14_COMP33_1.csv:17:DF.6`);
      PL.4's end cap in every topology (`16_Poly2_42.csv:8:PL.4`); NP.3a, NP.3c
      I and II, NP.5d I (`17_Nplus_44.csv:5`, `:7`, `:15`), PP.3a, PP.3c I and
      II and PP.5d II (`18_Pplus_48.csv:5`, `:7`, `:15`); HRES.5 and HRES.9
      (`33_ANALOG_DEVICE3_84.csv:6`, `:10`); MSLOT.1 and 14.6.1's slots in metal
      wider than 30 µm (`68_ESD8_Metal_Slotting_183.csv:2`,
      `drm_14_6_1.rst:4:prose`); and 3.3's notches, on the layers that Ledare
      draws (`drm_03.rst:8:prose`). Ledare draws rectangles alone, so of these
      it reaches the compound shapes, jogs and right-angled corners where its
      rectangles merge or meet, and no diagonal, slanted or tapered edge: DF.6's
      and HRES.9's compound bodies, not their diagonal or slanted ones; D9 codes
      the latter only where the same predicate holds them, as a GDS of another
      user's can have them. PRES.9a and HRES.12a have ambiguous Poly2 bodies
      without RES_MK; GDS does not carry the intended resistor class, so G27
      owns those two answers.

10. **D10, the antenna rules where the configured checks fall short** (built,
    Commit 0dac9f3a6 for gf180mcuD and commit 5e87b6659 for sky130A), in the
    package's own decks, as GF180MCU's deck codes its antenna rules in KLayout:

    - SKY130 (15 cases: Table Ig's records 5 to 18,
      `docs/rules/antenna/table-Ig-antenna-rules-s8p12.csv`, and antenna.rst's
      EGAR condition, line 54): Magic's partial walk starts above the gate
      plane, so poly and licon have no output. Its mcon/via contact areas come
      from contact tiles, rather than the original cut masks; the diode bonus
      and pAntennaShort's exemption were not established. Table Ig is sky130A's:
      it alone names S8PIR-10R and S8PF-10R\*, whose met5 is at least 1.6 µm
      wide (the criteria page, `02-mins.csv`, Metal 5), as sky130A's m5.1 holds
      it, against 0.8 µm in every other flow. D11 moved the other four tables'
      44 ledger entries to `not_applicable`, and the index dropped their 44
      rows: 43 had answered `no_requirement`, as not applying to this variant,
      and Ia's record 11 `absent`, on `pad`;
    - SKY130's Table Ig and EGAR geometry are checked in the package's own
      KLayout deck. Magic's antenna deck is retired: it reports a gate connected
      to pAntennaShort on a long Metal1 wire. The retirement record maps its
      nine declarations to the new outputs. Magic's different metal figures are
      extraction-stack heights; its Via1 3/18 is a tech-file error. Neither is
      an additional antenna rule. G15 owns a diode's reverse bias and Ledare's
      antenna-diode technique. The SKY130 part is built in commit 5e87b6659;
    - GF180MCU (13 cases): the deck's ratio helper credits a connected n-well's
      area where ANT.16 credits every directly connected COMP, including taps
      (ANT.2 to ANT.12 and ANT.16, `27_ANTENNA1_66.csv` and
      `28_ANTENNA2_67.csv:2`). Its option-B MIM stages join FuseTop too early at
      Via3 and Metal4, and at Via4 and Metal5 short the top plate to Metal4's
      bottom-plate net. The own deck checks physical Via4 and Metal5 nets while
      excluding PDK-reported ratios. MIMTM.10 and MIMTM.4 make ANT.15
      unbreakable on a physical variant-D top plate. The GF part is built in
      Commit 0dac9f3a6. The repository's patches of the deck (commit 80aceb178)
      have since fixed the credit and the plate stages, replacing the own deck's
      antenna checks and the unchecked cases of the PDK short's false positives.
      With commit 0dac9f3a6 and commit 5e87b6659 merged, D10 has no remaining
      index row.

11. **D11, the ledger's data that the index's exceptions rest on** (built,
    Commit ec4aec4a5). At the base, 59 cases and 4 rows of guidance concerned
    layers or devices Ledare cannot draw, while the ledger's needs did not name
    them. The index had 41 sky130A and 22 gf180mcuD `not_yet: "D11"` case rows,
    four paired with guidance rows answered unchecked. The step corrected the
    ledger, added case-level needs to rules.proto, and made the index answer
    these rows absent, but for gf180mcuD's 2K and 3K HRS cases: their layers are
    the 1K HRS's, and only the class tells them apart, so they waited for G27,
    whose LVS part (commit b3a62ae11) answers them by `lvs`, as it does the 1K's
    case. The ledger's needs now name:

    - a rule's layer or device class that its words or tables define and its
      needs leave out: hvi (75/20) for 16 of hv.rst's requirements, where it
      stands for the section's tags, diff:hv and vhvi, as Magic recognizes their
      named classes only on HVI (sky130A.tech's `mvnfet` and `mvpfet`), with the
      needs of the very-high-voltage ones (lines 189 to 231) narrowed to the 16
      V classes; hvi for hvnwell.10, whose Hnwell is "Nwell AND Hvi" (layers,
      Table C3); areaid.ed (81/19) for difftap.12's ESD_nwell_tap, and for
      ncm.4, whose needs name it as an area, which `absent` can't name; tunm
      (80/20) for tunm.4; the low-Vt, SRAM core, VPP, SONOS and deep n-well
      devices of six footnotes of the LVS key (`table-f2a-lvs-key.rst`, lines 10
      to 27), the UHV diode by the LVS table's layout model, `dnwhvdiode_psub`;
      the fuses, generic poly, diffusion and n-well resistors, varactors, RF ESD
      diodes and VPP capacitors of six extraction rules (rcx's `.res.2`,
      `.res.3`, `.res.5`, `.cnwvc.1`, `.crfesd.1`, `.xcmvpp.1`); the standard
      cells of five libraries (foundry-provided.rst, lines 131 to 247); and on
      GF180MCU, the eight devices of the truth table that Ledare doesn't draw
      (the diffusion resistors, the N+ poly resistors, the salicided P+ poly
      resistor and the n-well resistor, whose models the pinned library has, as
      `nplus_u`), the metal resistors (`rm1` to `rm4` and `tm11k`) and the OTP
      cell that notes 11 and 12 of 4.1 ask to be marked (`drm_04_1.rst:32`,
      `:34`), YMTP_MK or MCELL_FEOL_MK, either of which breaks note 13's "not
      supported" (`:36`), YMTP_MK for 10.13's YMTP cells (`drm_10_13.rst:4`),
      7.4's n-well resistor (`drm_07_05.rst:4`), Dualgate for 14.3.4's items 1
      and 2, and the ten BJTs of 10.6.1, case and guidance;
    - needs of a case, where a case needs more than its rule: YMTP_MK,
      NEO_EE_MK, OTP_MK and the SRAM marks of NW.2a's, DF.4d's, PL.5a's and
      PL.5b's remaining cases, and the extended-drain FETs, the `extenddrain`
      cells with their 16 V and 20 V models, whose sources nsd.8, nsd.9, psd.8
      and psd.9 exempt;
    - SKY130's antenna tables Ia, Ib, Ic and Ie, 44 entries, moved to
      `not_applicable` as another flow's (D10), whose rows the index then drops;
    - errors.csv's viatop.1 to viatop.7, moved to `not_applicable`: none of
      sky130A's pinned layer maps defines ViaTop, whose 72/44 pair the ledger
      had given without a source; the index drops their 7 rows.

    Each PDK's `needs_names_test` in the package holds every need to the pinned
    sources: a layer's GDS pair and name to a layer map, and a device class
    written as an identifier to the manual or the device library. It also found
    81/23 named `diode_id`, which the maps call areaid.de, and
    `nfet_g11v0d16v0`, the manual's page for a cell and a model that its groups
    already named.

    The ledger edit reruns every layout's DRC action, as it is an input of the
    check (third_party/drc/docs/decisions.md, "The ledger classifies each
    reported output as a rule or guideline.").

The user, on 2026-11-03, gave D7's guideline direction:

> I think it would be a shame to just not code it. It sounds to me like it could
> be worth to have a separate sign-off checklist that is explicitly soft
> guidelines, and say what the guidelines are for (if all of the guidelines are
> for yield we could just call it yield guidelines). This way, an agent who is
> designing an IC block can look at them and make a judgement about if they want
> to optimize for area or whatever over potential yield, or if they want to play
> it safe yield-wise. This tradeoff cannot really be made until you get to the
> IC block design level, where you know what your target specs and goals for the
> block are

and then:

> I like the option 2 (on by default) approach. What would make this even better
> than how Ledare works today is to place the guideline-level checks separately
> from the hard rules in the sign-off list. That way, a bypassed "Not OK" for a
> rule vs a guideline is more easy to tell apart

Option 2 makes a guideline on by default: a finding fails the block unless the
block declines that guideline, with a reason. A declined guideline is rated Not
OK with that reason in a Guidelines part of the sign-off table, apart from
rules. Commit 2e2e11f62 built the package's separate guideline decks, labelled
by purpose; the reports count rule violations and guideline findings separately.
DMF.5 is a partial guideline-deck check there. I5 adds Ledare's separate
sign-off. This revisits signoff.md's decision 5, which made a guideline with a
figure fail like a rule; I5 records the revised decision in verification.md.
Where G13 draws DMF.5's end pads, Ledare's sign-off rates a DMF.5 finding on a
landing that Ledare generated Not OK with the blocker that the end-pad pass
recorded at its cut, room not allowing a pad or the pad left out to keep a
mirrored pair alike, and doesn't fail the block for it; one at a cut where the
pass recorded no blocker fails, as a difference between Ledare's reading of
DMF.5 and the deck's (decisions/verification.md, "G13's check reads the finished
cell apart from the width pass, ...").

## Decisions

Each keeps its proposed options and the facts that bore on it. On 2026-11-02 the
user decided 2, 3, 5 and 6: "The recommendations for decisions 2, 3, 5, 6 look
good." On 2026-11-04 the user revised 3, and deferred D8, which 9 describes.

01. **A package apart from Ledare, and where.** Its original place was decided
    by the user on 2026-11-02, "Please use drc/"; and that nothing in it names
    Ledare, the user the same day: "I would prefer if this was done so that drc/
    does not name Ledare"; and that visibility enforces it: "I think it's ok to
    restrict Ledare's visibility, it's good to enforce the dependency
    directions". *Recommended:* `drc/`, depending on no circuit or framework
    package, named by what it does, with its own README and docs, naming no user
    of it, as its independence test holds; `ledare` depends on it, and its
    visibility keeps the package from depending on it. It can become a project
    of its own later, its boundary already drawn. *Alternatives:* a name of its
    own, as Ledare has, if it is to be published apart (the name decides nothing
    else); a repository of its own from the start (versions and releases to keep
    before the package has proven itself); inside `ledare` (the boundary only by
    convention, and the decks' code beside Ledare's checks, as this proposal's
    first draft had it).
02. **Its own deck's language.** *Recommended:* KLayout's DRC language, which
    the PDKs' KLayout decks are written in, whose region, edge, net and device
    operations the rules need, and which reads the GDS as the masks are made
    from it. *Alternatives:* Python over the GDS, with gdstk or KLayout's Python
    module (one language with its tests, but each geometric operation the
    package's to write and test); Python over Ledare's cells (not possible apart
    from Ledare).
03. **Its line beyond geometry.** Revised by the user on 2026-11-04: "For the
    rules and guidelines that go beyond geometry, I think we could add those
    things to pdk_rules.md instead, and keep drc_package.md to geometry-level
    DRC checks, and pdk_rules.md to checks that need tighter integration with
    Ledare." *Decided:* the package checks what a GDS's geometry shows, the
    connectivity that a deck rebuilds from it included (an antenna ratio, a
    space between two nets' shapes); a check that needs what the GDS doesn't
    carry, a net's voltage, a device's class, a simulation, an extraction or a
    block's statement, is Ledare's, a step of pdk_rules.md: a space by the
    voltage between two nets, a device's W and L against its class's table, the
    PDK's extraction rules, electromigration, the voltages at DC states and in
    activities, matching, and `Layout.finish`'s invariants
    ([Beyond geometry](#beyond-geometry)). That "geometry-level" includes the
    connectivity that a GDS shows, which the PDKs' decks rebuild for their
    antenna rules, and that "beyond geometry" is what the GDS doesn't carry, the
    coordinator decided on 2026-11-04, under the user's split; it keeps the
    antenna ratios, D10, and the spaces between two nets' shapes the package's.
    *Replaced:* the recommendation decided on 2026-11-02, the layout and per-net
    annotations, later: a space by the voltage between two nets and devices' W
    and L against a table in the package, each rebuilding the nets from the GDS
    as the PDK's decks do (more of the PDKs' rules in one place for any user,
    but a format of annotations that only Ledare would write, and Ledare's
    devices' classes and nets' voltages, which it has, written out for the
    package to read again). *Alternative:* the package also takes a table of
    each wire's current and each device's voltages and holds them to the PDK's
    figures (more useful to others, but a format that only Ledare would write,
    and the sign-off answers and estimates moved out of Ledare with it).
04. **What it takes over from pdk_rules.md.** That proposal is decided, so this
    amends it: *Recommended:* the parsers of the manuals, the pinned sources and
    the completeness of rule IDs move to the package, whose ledger answers every
    rule's coverage, with the sweep of the sources (its check 6); the index
    keeps the four parts of the rules that need Ledare, the flagged rules' and
    the guidelines', its check part pointing to the ledger where the check is a
    geometric rule's, and gains a row for each rule that the ledger has as
    neither `full` nor `not_applicable`, answering what the decks leave by its
    own answers, a check of Ledare's, a later step, the chip's, not applying or
    unchecked, so that the ledger names no check of Ledare's and the index's
    test shows Ledare's coverage complete; and 8 of its 25 later steps that
    aren't built become the package's checks: G1, G3's check, G14, G16's check,
    G23's check, G24, G25 and G26 (G23's drawing is Ledare's, D0), the other 17
    staying Ledare's. Revised on 2026-11-04, by decision 3 as revised: G3's
    check and G16's read a block's statement, of butted taps and of
    fill-sensitive areas, and are Ledare's, pdk_rules.md's. G16's check holds
    NDMY over a MIM's bottom plate too: the package has no MIM-only NDMY rule,
    as no published requirement asks for one (gf180mcuD/own_rules.md, "MIM fill
    exclusion reading"). So 6 are the package's checks, G1, G14, G23's, G24, G25
    and G26; each step left is the package's or Ledare's alone. *Alternative:*
    pdk_rules.md as decided, the package's ledger beside it (two lists keyed by
    the same IDs, each with a parser of the same manuals). The built split is
    the package's complete-ID ledger and Ledare's per-case coverage index. The
    user's D7 direction was: "Your suggestions for D7 sound good, please go
    ahead". Commit 459b8d310 built G1's straight-gate check, G14's shape checks
    and G26's nearest-side checks, and no G16 rule, as none asks for NDMY over a
    MIM; commit 4b792df84 built G24. G3, G16 and DFM.11 remained open, the first
    two Ledare's; G16 is built since, Ledare's alone. The earlier draft treated
    DMF.5 as a gating rule; the 2026-11-03 guideline direction above replaced
    that approach. Commit 2e2e11f62 built the separate guideline decks, moved
    PL.3b and the SH.\* checks there, and added DMF.5's geometric part as a
    guideline. It also moved SKY130's m2.3c there. I5 adds the separate Ledare
    sign-off for their findings.
05. **Its fixtures.** *Recommended:* two per rule of its own deck, written with
    gdstk in its tests, one that breaks the rule, which only its deck reports,
    and one that meets it, which every deck passes; later (D5), two per rule
    that a PDK's deck is relied on for, the about 240 that apply to what Ledare
    draws, and the rest of the ledger's as a step answers again the index's rows
    of not applying that held them. *Alternatives:* D5 for every `full` and
    `partial` rule of the ledger at once (every claim of the package's
    confirmed, for anyone's layout; about 60 more rules today, 13 of SKY130's
    and 44 of GF180MCU's, which no layout of Ledare's reaches, and more once D2
    has read the rest); one fixture per family (n/psd.\*, rpm.\*), breaking each
    rule in turn (fewer files, the same checks; a step may group them where a
    family shares its drawing); fixtures for its own deck alone, the PDK's decks
    trusted by the reading (what let licon.16's dead check stand). The user
    refined this on 2026-11-02: "Yeah, it seems potentially a bit weak to have
    just two unit tests for every rule", then "I think it would make sense to
    use judgement per rule about how the test coverage should be designed." GF's
    D5 fixtures landed in commit a7640186c; SKY130's D5 landed in commit
    ce2e81023. The fixture count follows each rule's needed cases. The fixed
    two-per-rule minimum proposed above is superseded.
06. **Which rules its deck codes.** *Recommended:* every rule that applies and
    that no PDK deck checks in full, of what they miss alone, those that
    Ledare's layouts break or that a block's parameters or placement reach first
    (D1), the rest after (D3), and Magic's share when its DRC retires (decision
    8); and a case that SkyWater's own errors.csv describes no wider than the
    decks, huge metal's corners (m1.3a, m2.3a, m3.3c, m4.5a), by the manual's
    words, as the manual is the rule and errors.csv a description of checks.
    *Alternatives:* the first 13 alone, the rest held by construction (fewer
    rules, the rest unchecked until a change breaks one unseen); huge metal's
    corners by errors.csv's scope (no check).
07. **poly.9's reading, and the strips' space.** "Poly resistor spacing to poly
    or spacing (no overlap) to diff/tap", 0.48 µm, and errors.csv's r530, "0.48
    min. spacing of poly resistor & poly", would hold two strips 0.48 apart; the
    PDK's generator draws res_high_po's and res_xhigh_po's strips 0.48 apart,
    but the generic poly resistor's, the "poly resistor" of poly.3, 0.21 apart,
    and Magic holds precision resistors 0.21 apart, citing poly.2, both of which
    read poly.9 as of other poly. Either way the strips widen: licon.2c needs
    0.35 µm, and npc.5 with npc.2 0.46. *Recommended:* 0.48 µm, which costs 0.02
    µm a gap beyond what the other two need, meets poly.9 by either reading and
    the criteria page's POLYRSPC, 0.48 "to reduce CD variation" (pdk_rules.md's
    G23), and is what the PDK's generator draws for this resistor; the package's
    deck codes poly.9 by its words. *Alternative:* 0.46 µm, licon.2c and npc.5
    met, poly.9 read as Magic and the generic resistor's generator read it (0.02
    µm a gap saved). D0 built the 0.48 µm strips in commit a6e3f2544. The user
    authorised D0's fixes: "I approve merging commit ed88529ac and commit
    2ce6a028c, please do that and then proceed with D0's other fixes". Commit
    29c9802b7 built capm.10 and rc_lowpass's move, and capm.6 uses the bound of
    20\. This records that work alone.
08. **Magic's DRC on sky130A.** *Recommended:* retired from sign-off once the
    package's deck codes what Magic alone checks, the 30 rules in full, its
    share of the two that the decks check together, and its part of the 19 of
    the 21 checked in part that it holds a part of, each with its fixtures
    passing (D6), so that both PDKs check geometry with one engine; Magic stays
    for extraction and LVS. At D6, it still ran the antenna check, which D10
    retires. *Alternative:* Magic's DRC kept beside the package's deck (a second
    reading of the rules that costs little to run, and whose bugs and contact
    model the package's fixtures would show anyway). The user confirmed on
    2026-11-02: "I can confirm decision 8 already now. Moving away from Magic is
    a good thing imo." D6 in commit 585c40a3f retired `drc(full)` from the
    package's SKY130 configuration and mapped 275 declarations, rather than only
    the 30 full rules estimated above. Magic still performs extraction and LVS.
    D10 subsequently retired its antenna check after reproducing the
    pAntennaShort false positive.
09. **The decks' bugs.** *Recommended:* the package patches none of the PDK's
    decks and checks what they miss; each bug that a fixture shows is reported
    to the deck's upstream project, the fixture as its reproducer, if and when
    the user decides to send them, as a report is public once sent.
    *Alternatives:* patched copies of the PDK's decks (Ledare's copies of a
    PDK's files, and a patch to carry through each update); no reports (every
    user of the open PDKs keeps the gaps). The user decided on 2026-11-02: "I
    think it's worth having a specific file that notes any bugs found in the
    process so that issues can be reported upstream and not be forgotten, but
    don't patch existing decks." That file is
    `third_party/drc/upstream_bugs.txtpb`. Nothing has been sent upstream. The
    user deferred D8 on 2026-11-04: "Also, let's defer D8 for now." The
    package's decisions since allow a patch that fixes a reproduced bug in an
    LVS deck's comparison (commit d1d65aa7a), or in a DRC deck's check whose
    right answer the PDK's own sources establish (commit 80aceb178), the finding
    recording it as its workaround (third_party/drc/docs/decisions.md, "The
    package adds no patch and runs decks and tools as pinned, but for a patch
    ...").
10. **sky130A's MiM rules, which SkyWater publishes as N/A.** The periphery
    rules' capm section is written for capm on met2, every figure N/A, and
    errors.csv has no capm.\* check; the decks hold sky130A's MiM on met3 at
    figures of their own, capm.1's 1.0 µm and capm.2a's 0.84, which have no
    published source that this reading found, while the criteria page gives 2
    and 0.84 µm (CAPMCD, CAPMCDSP) and an aspect ratio of 20 (MiM_AR).
    *Recommended:* the package holds them by the decks' reading, each rule one
    metal up (met3 for met2, via3 for via2), and capm.10 by its words for the
    layers below a bottom plate (nwell, diff, tap, poly, li1, met1, and met2 one
    metal up), each output saying it is that reading, not SkyWater's figure;
    capm.6 at the criteria page's 20; D9 later reads capm.12's 900 um2 bound
    from the pinned Magic MiM generator. rc_lowpass's vss moves (D0).
    *Alternatives:* capm.10 by its literal layers, without met2 (rc_lowpass
    moves either way); capm's rules left to the decks, unread further, as N/A
    (no capm.10, capm.6 or capm.12, and the decks' figures standing without a
    source). The same D0 authorisation quoted under decision 7 covers this work:
    Commit 29c9802b7 built capm.10 and rc_lowpass, with capm.6 bounded at 20.
11. **A complete ledger, and Ledare's coverage shown complete, rule by rule, in
    Ledare.** Decided: the user, on 2026-11-02, "I think it would also be good
    if the ledger in drc/ is actually complete, as in includes all of the rules
    of the PDK", with Ledare's checks and named exceptions, the layers and
    devices that it never draws among them, showing its coverage complete; the
    exceptions by rule: "I think doing it by rule is ok, the additional
    maintenance burden is likely small because the rule set rarely changes"; and
    the check's logic in Ledare: "It's enough for drc/ to present the data in a
    clear format. Completeness might be subtly different things for different
    users". So D2 reads what this reading didn't (272 of SKY130's periphery
    entries, GF180MCU's tables of the layers that Ledare doesn't draw, both
    PDKs' prose rules, and the 100 read but not followed up, a reading about the
    size of this one), and pdk_rules.md's index answers each rule that the decks
    don't check in full, its test Ledare's coverage test
    ([How Ledare uses it](#how-ledare-uses-it)). *Rejected:* the rules not read
    left as such until a user needs them (cheaper now, but the package would
    claim nothing of them, and no coverage could be shown complete); exceptions
    by need or by reason, each covering every rule that needs a layer or has a
    reason (fewer rows, but an exception could cover a rule that it shouldn't,
    and the rule set rarely changes); the completeness check in the package,
    with a format of a user's checks and exceptions (one logic for every user,
    where completeness can differ between them). Commit 0946950ee built the
    ledger's strict needs: all-of requirements, any-of groups, and exemption
    contexts outside needs. Ledare's index applies those requirements to its
    descriptor without treating exemptions as prerequisites.

## What it leaves out

- **SkyWater's own deck and its latch-up and soft rules**, Calibre's, under NDA.
  The package isn't SkyWater's deck: a tape-out still runs the foundry's or the
  shuttle's checks.
- **The rules that the package's decks don't check by their kind**: the
  copper-only, `not_applicable`; the chip's (density, pads, scribe, die
  corners), `none` for `whole_chip`, which pdk_rules.md's index answers rule by
  rule as the chip's.
- **The rules of layers and devices that Ledare doesn't draw**, beyond their
  reading in the ledger: Ledare's index answers them absent, and the package
  codes what its decks miss of them when a user draws them, not for their own
  sake, as the user limited the scope on 2026-11-04.
- **What needs more than a GDS carries**, a net's voltage, a device's class, a
  simulation, an extraction or a block's statement: Ledare's, pdk_rules.md's
  steps ([Decisions](#decisions), 3).
- **errors.csv's names that no periphery rule has**: the masks that SkyWater
  derives, metblk.\* and chipint.\*, answered once by the ledger as derived
  masks, which no GDS draws.
- **poly.X.1's list**, spec 001-02735, which isn't published.
- **Extraction and LVS**, Magic's, which has its own problems, as the user
  notes, and is a question of its own; KLayout's LVS engine, which GF180MCU
  ships a deck for, is where it could go. SkyWater's extraction rules and the
  PDKs' device recognition, which Ledare's extraction and LVS hold or not, are
  pdk_rules.md's G27.
- **The descriptor's figures against the decks'**, framework_feedback.md's
  "Nothing checks a PDK descriptor against its deck's rules", which the ledger
  could carry later, each rule's figure beside its answer.
- **The fully checked rules' readings**, until D5's fixtures confirm them: a
  `full` entry without fixtures is the reading's word, as its coverage document
  says.

## Appendix A: SKY130

Every rule of SkyWater's periphery rules that applies to what Ledare draws (161
rows; a rule in more than one row of SkyWater's tables, as x.2, has a row for
each), with what each deck checks of it and where: `tech:<line>` is
sky130A.tech, with the rule its message names, `mr:<line>` sky130A_mr.drc, with
its output. Full, Part and None as
[How each rule was read](#how-each-rule-was-read) defines them.

| Rule | SkyWater's words | Magic | KLayout | What neither checks |
| -- | -- | -- | -- | -- |
| x.1b | Data for SKY130 layout and mask on all layers except those mentioned ... | None | Part (mr:1506 <layer>\_OFFGRID) | Off-grid vertices on capm (and on 66/13 and pin shapes) are flagged by neither deck |
| x.2 | Angles permitted on: diff | Full (tech:4314 x.2) | Part (mr:1528 diff_angle) | – |
| x.2 | Angles permitted on: diff except for: - diff inside "advSeal_6µm\* OR ... | Full (tech:4314 x.2) | Part (mr:1528 diff_angle) | – |
| x.2 | Angles permitted on: tap (except inside areaid.en), poly ... | Part (tech:4314 x.2; tech:4380 x.2; tech:4584 x.2; ...) | Part (mr:1536; mr:1559 li_angle; mr:745) | – |
| x.2 | Angles permitted on: via3 and via4. Anchors are exempted. | None | Full (mr:1300 via3.1; mr:1386 via4.1; mr:1575) | – |
| x.3 | Angles permitted on all other layers and in the seal ring for all the ... | Part (tech:4610 x.3a; tech:4648) | Part (mr:1507 <layer>\_angle) | Off-45-deg edges on nwell, nsdm, psdm, npc, rpm and 66/13 whose corners are all >= 45 deg (metals are covered by Magic) |
| x.3a | Angles permitted on all other layers except WLCSP layers (pmm, rdl, ... | Part (tech:4610 x.3a; tech:4648) | Part (mr:1507 <layer>\_angle) | Off-45-deg edges on nwell, nsdm, psdm, npc, rpm and 66/13 whose corners are all >= 45 deg (metals are covered by Magic) |
| x.5 | All "pin"polygons must be within the "drawing" polygons of the layer | None | None | Pins outside their drawing shapes go unflagged |
| x.6 | All intra-layer separation checks will include a notch check | Full (tech:4196) | Full (mr:320) | – |
| x.10 | Res purpose layer for (diff, poly) cannot overlap licon1 | None | None | A licon overlapping 66/13 (or diff res id) is flagged by neither deck |
| x.22 | / No floating interconnects (poly, li1, met1-met5) or capm allowed; ... | None | None | Floating poly, li, met1-met5 and capm are flagged by neither deck |
| nwell.1 | Width of nwell | Full (tech:4195 nwell.1) | Full (mr:316 nwell.1) | – |
| nwell.2a | Spacing between two n-wells | Full (tech:4196 nwell.2a) | Full (mr:320 nwell.2a) | – |
| nwell.2b | Manual merge wells if less than minimum | Full (tech:4196 nwell.2a) | Full (mr:320 nwell.2a) | – |
| nwell.4 | All n-wells will contain metal-contacted tap (rule checks only for ... | Full (tech:4199 nwell.4; tech:1712) | None | – |
| difftap.1 | Width of diff or tap | Part (tech:4216 diff/tap.1) | Full (mr:416 difftap.1_a; mr:442 difftap.1_c) | – |
| difftap.2 | Minimum channel width (Diff And Poly) except for FETs inside ... | Full (tech:4771 diff/tap.2) | None | – |
| difftap.3 | Spacing of diff to diff, tap to tap, or non-abutting diff to tap | Full (tech:4227 diff/tap.3; tech:4274 diff/tap.3) | Full (mr:446 difftap.3) | – |
| difftap.4 | Min tap bound by one diffusion | Part (tech:4224 diff/tap.4; tech:4225 same, n-tap on p-diff) | None | A tap butted to a same-doped diff |
| difftap.5 | Min tap bound by two diffusions | Part (tech:4299 diff/tap.5; tech:4300 diff/tap.5) | None | A tap between two same-doped diffs |
| difftap.6 | Diff and tap are not allowed to extend beyond their abutting edge | Part (tech:4280 psd.5a, psd.5b, nsd.5a, nsd.5b) | None | Same-doped diff/tap abutments |
| difftap.7 | Spacing of diff/tap abutting edge to a non-conciding diff or tap edge | Part (tech:4280 psd.5a, psd.5b, nsd.5a, nsd.5b) | None | Offsets from 0.125 um to under 0.13 um, and same-doped abutments |
| difftap.8 | Enclosure of (p+) diffusion by N-well. Rule exempted inside UHVI. | Part (tech:4254 diff/tap.8; tech:2823; tech:2647) | None | p+ diff entirely outside nwell (Magic reads it as a p-tap) |
| difftap.9 | Spacing of (n+) diffusion to N-well outside UHVI | Full (tech:4242 diff/tap.9) | None | – |
| difftap.10 | Enclosure of (n+) tap by N-well. Rule exempted inside UHVI. | Full (tech:4250 diff/tap.10) | None | – |
| difftap.11 | Spacing of (p+) tap to N-well. Rule exempted inside UHVI. | Full (tech:4246 diff/tap.11) | None | – |
| n/psd.1 | Width of nsdm(psdm) | None | Full (mr:606 nsdm.2; mr:695 psdm.2) | – |
| n/psd.2 | Spacing of nsdm(psdm) to nsdm(psdm) | None | Full (mr:602 nsdm.1; mr:691 psdm.1) | – |
| n/psd.3 | Manual merge if less than minimum | None | Full (mr:602) | – |
| n/psd.5a | Enclosure of diff by nsdm(psdm), except for butting edge | None | None | Drawn nsdm/psdm enclosure of diff by 0.125 um |
| n/psd.5b | Enclosure of tap by nsdm(psdm), except for butting edge | None | None | Drawn nsdm/psdm enclosure of tap by 0.125 um |
| n/psd.6 | Enclosure of diff/tap butting edge by nsdm (psdm) | None | None | Each drawn implant reaching the diff/tap butting edge |
| n/psd.7 | Spacing of NSDM/PSDM to opposite implant diff or tap (for ... | None | None | Drawn nsdm/psdm spacing of 0.13 um to opposite-implant diff or tap |
| n/psd.8 | Nsdm and psdm cannot overlap diff/tap regions of opposite doping | None | Part (mr:726 nsdm_psdm_overlap) | nsdm and psdm both over a tap |
| n/psd.9 | Diff and tap must be enclosed by their corresponding implant layers. ... | Part (tech:2686; tech:4254 diff/tap.8; tech:3006) | None | Diff inside nwell, and tap, not covered by its implant |
| n/psd.10a | Min area of Nsdm | None | None | Drawn nsdm area (0.265 um^2) |
| n/psd.10b | Min area of Psdm | None | None | Drawn psdm area (0.255 um^2) |
| n/psd.11 | Min area of n/psdmHoles | None | None | Area of holes in nsdm/psdm (0.265 um^2) |
| npc.1 | Min width of NPC | None | Full (mr:548 npc.1) | – |
| npc.2 | Min spacing of NPC to NPC | None | Full (mr:550 npc.2) | – |
| npc.3 | Manual merge if less than minimum | None | Full (mr:550 npc.2) | – |
| npc.4 | Spacing (no overlap) of NPC to Gate | None | None | Drawn npc spacing of 0.09 um to gates, and npc over a gate |
| npc.5 | Max enclosure of poly overlapping slotted_licon by npcm (merge ... | None | None | Maximum 0.095 um npc(m) enclosure of poly at slotted licons |
| poly.X.1 | All FETs would be checked for W/Ls as documented in spec 001-02735 ... | Part (tech:4771 diff/tap.2; tech:4333 poly.1a) | None | The MRGA's allowed W/L set beyond min W 0.42 / min L 0.15 |
| poly.1a | Width of poly | Full (tech:4333 poly.1a) | Full (mr:488 poly.1a) | – |
| poly.2 | Spacing of poly to poly except for poly.c2 and poly.c3; Exempt cell: ... | Full (tech:4334 poly.2; tech:4352 poly.2) | Full (mr:494 poly.2) | – |
| poly.3 | Min poly resistor width | Full (tech:4839 P+ poly.1a; tech:4831 poly.3) | None | – |
| poly.4 | Spacing of poly on field to diff (parallel edges only) | Full (tech:4336 poly.4) | None | – |
| poly.5 | Spacing of poly on field to tap | Full (tech:4783 poly.5; tech:4785 poly.5) | None | – |
| poly.6 | Spacing of poly on diff to abutting tap (min source) | Full (tech:4792 poly.6; tech:4794 poly.6) | None | – |
| poly.7 | Extension of diff beyond poly (min drain) | Full (tech:4342 poly.7; tech:4345 poly.7) | None | – |
| poly.8 | Extension of poly beyond diffusion (endcap) | Full (tech:4347 poly.8) | None | – |
| poly.9 | Poly resistor spacing to poly or spacing (no overlap) to diff/tap | Part (tech:4842 poly.9; tech:4845 poly.9; tech:4848 poly.9; ...) | None | A precision resistor to another precision resistor's poly is held only at 0.21 um, not 0.48 |
| poly.10 | Poly can't overlap inner corners of diff | Full (tech:4349 poly.11) | None | – |
| poly.11 | No 90 deg turns of poly on diff | Full (tech:4349 poly.11) | None | – |
| poly.12 | (Poly NOT (nwell NOT hvi)) may not overlap tap; Rule exempted for ... | None | None | Poly on tap outside nwell isn't checked as such |
| rpm.1a | Min width of rpm | Full (tech:4427 rpm.1) | Full (mr:518 rpm.1a) | – |
| rpm.1b | Min/Max prec_resistor width xhrpoly_0p35 | Part (tech:4839 P+ poly.1a) | None | The maximum (width exactly 0.35 um) isn't checked |
| rpm.1g | Only 1 licon is allowed in xhrpoly_0p35 prec_resistor_terminal | None | None | One licon per xhrpoly_0p35 terminal is unchecked |
| rpm.2 | Min spacing of rpm to rpm | Full (tech:4428 rpm.2) | Full (mr:522 rpm.2) | – |
| rpm.3 | rpm must enclose prec_resistor by atleast | None | None | RPM's 0.2 um enclosure of the resistor is unchecked |
| rpm.4 | prec_resistor must be enclosed by psdm by atleast | None | None | psdm's 0.11 um enclosure of the resistor is unchecked |
| rpm.5 | prec_resistor must be enclosed by npc by atleast | None | None | npc's 0.095 um enclosure of the resistor is unchecked |
| rpm.6 | Min spacing, no overlap, of rpm and nsdm | Part (tech:4371 rpm.3 + rpm.6 + nsd.5a) | None | Drawn nsdm to rpm spacing and overlap |
| rpm.7 | Min spacing between rpm and poly | Full (tech:4373 rpm.3 + rpm.7; tech:4354 rpm.7 + rpm.3) | None | – |
| rpm.8 | poly must not straddle rpm | Full (tech:4373 rpm.3 + rpm.7) | None | – |
| licon.1 | Min and max L and W of licon (exempt licons inside prec_resistor) | Part (tech:4442 licon.1; tech:4444 licon.1; tech:4443 licon.1; ...) | Full (mr:745 licon.1_c; mr:755 licon.1) | – |
| licon.1b | Min and max width of licon inside prec_resistor | None | None | Slot width (exactly 0.19 um) is unchecked |
| licon.1c | Min and max length of licon inside prec_resistor | None | None | Slot length (exactly 2.0 um) is unchecked |
| licon.2 | Spacing of licon to licon | Part (tech:4461 licon.2; tech:4463 licon.2; tech:4465 licon.2; ...) | Full (mr:750 MR_licon.SP.1) | – |
| licon.2b | Min spacing between two slotted_licon (when the both the edges are ... | None | None | Slot-to-slot spacing (0.35 um) is unchecked |
| licon.2c | Min spacing between two slotted_licon (except for rule licon.2b) | None | None | Lateral slot-to-slot spacing (0.51 um) is unchecked |
| licon.2d | Min spacing between a slotted_licon and 0.17um square licon | None | None | Slot to square-licon spacing (0.51 um) is unchecked |
| licon.3 | Only min. square licons are allowed except die seal ring where licons ... | Part (tech:4442 licon.1) | Full (mr:755 licon.1; mr:745 licon.1_c) | – |
| licon.4 | Licon1 must overlap li1 and (poly or diff or tap) | Part (tech:4442 licon.1) | None | A licon with no li over it, or no poly/diff/tap under it, passes both decks |
| licon.5a | Enclosure of licon by diff | Full (tech:4489 licon.5a; tech:4491 licon.5a) | None | – |
| licon.5b | Min space between tap_licon and diff-abutting tap edge | Full (tech:4499 licon.5b; tech:4501 licon.5b) | None | – |
| licon.5c | Enclosure of licon by diff on one of two adjacent sides | Full (tech:4504 licon.5c; tech:4506 licon.5c) | None | – |
| licon.6 | Licon cannot straddle tap | Part (tech:4443 licon.1; tech:4445 licon.1; tech:4499 licon.5b) | None | – |
| licon.7 | Enclosure of licon by one of two adjacent edges of isolated tap | Full (tech:4514 licon.7; tech:4516 licon.7) | None | – |
| licon.8 | Enclosure of poly_licon by poly | Full (tech:4547 licon.8) | None | – |
| licon.8a | Enclosure of poly_licon by poly on one of two adjacent sides | Full (tech:4549 licon.8a) | None | – |
| licon.9 | Spacing, no overlap, between poly_licon and psdm; In ... | Part (tech:4471 licon.9 + psdm.5a) | None | Drawn psdm to poly licon spacing and overlap |
| licon.11 | Spacing of licon on diff or tap to poly on diff (except for all FETs ... | Full (tech:4474 licon.11) | None | – |
| licon.13 | Spacing (no overlap) of NPC to licon on diff or tap | None | Full (mr:762 licon.13; mr:769 licon.13_a) | – |
| licon.14 | Spacing of poly_licon to diff or tap | Full (tech:4469 licon.14) | None | – |
| licon.15 | poly_licon must be enclosed by npc by… | None | None | npc's 0.1 um enclosure of poly licons is unchecked |
| licon.16 | / Every source_diff and every tap must enclose at least one licon1, ... | None | None | That every tap and every source diffusion holds a licon |
| licon.17 | Licons may not overlap both poly and (diff or tap) | Full (tech:4474 licon.11; tech:4469 licon.14) | Full (mr:776 licon.17) | – |
| licon.18 | Npc must enclose poly_licon | None | None | That npc encloses each poly licon is unchecked |
| ct.1 | Min and max L and W of mcon | Part (tech:4592 mcon.1) | Full (mr:945 ct.1; mr:950 ct.1_a; mr:954 ct.1_b) | – |
| ct.2 | Spacing of mcon to mcon | Part (tech:4593 mcon.2) | Full (mr:958 ct.2) | – |
| ct.3 | Only min. square mcons are allowed except die seal ring where mcons ... | Part (tech:4592 mcon.1) | Full (mr:945 ct.1; mr:950 ct.1_a; mr:954 ct.1_b) | – |
| ct.4 | Mcon must be enclosed by LI by at least … | None | Full (mr:975 ct.4) | – |
| li.1.- | Width of LI (except for li.1a) | Full (tech:4560 li.1) | Full (mr:894 li.1) | – |
| li.3.- | Spacing of LI to LI (except for li.3a) | Full (tech:4563 li.3) | Full (mr:898 li.3) | – |
| li.5.- | Enclosure of licon by one of two adjacent LI sides | Part (tech:4575 li.5; tech:4578 li.5) | Full (mr:907 li.5) | – |
| li.6.- | Min area of LI | Full (tech:4582 li.6; tech:4452 li.6) | Full (mr:912 li.6) | – |
| capm.1 | Min width of capm | Full (tech:4891 capm.1) | Full (mr:803 capm.1) | – |
| capm.2a | Min spacing of capm to capm | Full (tech:4892 capm.2a) | Full (mr:807 capm.2a) | – |
| capm.2b | Minimum spacing of capacitor bottom_plate to bottom plate | Full (tech:4903 capm.11) | Full (mr:815 capm.2b; mr:821 capm.2b_a) | – |
| capm.3 | Minimum enclosure of capm (top_plate) by met2 | Part (tech:4899 capm.3) | Part (mr:826 capm.3) | Capm with no met3 under it is unchecked |
| capm.4 | Min enclosure of via2 by capm | Full (tech:4895 capm.4 - via3.4) | Part (mr:830 capm.4) | – |
| capm.5 | Min spacing between capm and via2 | Full (tech:4893 capm.5 - via3.4) | Full (mr:834 capm.5) | – |
| capm.6 | Maximum Aspect Ratio (Length/Width) | None | None | Maximum aspect ratio unchecked |
| capm.7 | Only rectangular capacitors are allowed | Full (tech:4897 capm.7) | None | – |
| capm.8 | Min space, no overlap, between via and capm | Full (tech:4901 capm.8 - via2.4) | None | – |
| capm.10 | capm must not straddle nwell, diff, tap, poly, li1 and met1 (Rule ... | None | None | Capm straddling nwell, diff, tap, poly, li1 or met1 is unchecked |
| capm.11 | Min spacing between capm to (met2 not overlapping capm) | Full (tech:4903 capm.11) | Full (mr:838 capm.11) | – |
| capm.12 | Max area of capm (um^2) | None | None | Maximum capm area unchecked |
| m1.1 | Width of metal1 | Full (tech:4601 met1.1) | Full (mr:980 m1.1) | – |
| m1.2 | Spacing of metal1 to metal1 | Full (tech:4602 met1.2) | Full (mr:985 m1.2) | – |
| m1.3a | Min. spacing of features attached to or extending from huge_met1 for ... | Part (tech:4622 met1.3a; tech:1784 m1_huge grown 0.28, minus m1_huge, and allm1; m1_huge = opening by 3.0 um at 1780; tech:4613 met1.3b) | Part (mr:990 m1.3ab) | met1 at 0.28 um or more from the huge metal but under 0.28 um from the attached part of a feature is held only to 0.14 um (the manual's 'to metal1' covers it; ... |
| m1.3b | Min. spacing of huge_met1 to metal1 excluding features checked by ... | Full (tech:4613 met1.3b; tech:4615 met1.3b) | Full (mr:990 m1.3ab) | – |
| m1.4 | Mcon must be enclosed by Met1 by at least …(Rule exempted for cell ... | Full (tech:4605 met1.4) | Full (mr:1006 791_m1.4; mr:1010 m1.4) | – |
| m1.5 | Mcon must be enclosed by Met1 on one of two adjacent sides by at ... | Full (tech:4607 met1.5) | Full (mr:1048 m1.5) | – |
| m1.6 | Min metal 1 area | Full (tech:4603 met1.6) | Full (mr:1035 m1.6) | – |
| m1.7 | Min area of metal1 holes | Full (tech:4619 met1.7; tech:1768) | Part (mr:1037 m1.7) | – |
| via.1a | Min and max L and W of via outside areaid.mt | Part (tech:4630 via.1a + 2 * via.4a; tech:3564 closing 0.06 then opening 0.26 merges 2-D clusters of cuts) | Full (mr:1075 via.1a; mr:1078 via.1a_a; mr:1084 via.1a_b) | – |
| via.2 | Spacing of via to via | Part (tech:4631 via.2 - 2 * via.4a; tech:3564 closing 0.06 then opening 0.26 merges 2-D clusters of cuts) | Full (mr:1089 via.2) | – |
| via.3 | Only min. square vias are allowed except die seal ring where vias are ... | Part (tech:4630 via.1a + 2 * via.4a; tech:3564 closing 0.06 then opening 0.26 merges 2-D clusters of cuts) | Full (mr:1075 via.1a; mr:1078 via.1a_a; mr:1084 via.1a_b) | – |
| via.4a | 0.150 µm Via must be enclosed by Met1 by at least … | Part (tech:3564 closing 0.06 then opening 0.26 merges 2-D clusters of cuts; tech:4632 via.5a - via.4a) | Full (mr:1109 via.4a; mr:1113 via.4a_a) | – |
| via.5a | 0.150 µm Via must be enclosed by Met1 on one of two adjacent sides by ... | Full (tech:4632 via.5a - via.4a) | Full (mr:1119 via.5a) | – |
| m2.1 | Width of metal 2 | Full (tech:4644 met2.1) | Full (mr:1137 m2.1) | – |
| m2.2 | Spacing of metal 2 to metal 2 | Full (tech:4645 met2.2) | Full (mr:1144 m2.2) | – |
| m2.3a | Min. spacing of features attached to or extending from huge_met2 for ... | Part (tech:4660 met2.3a; tech:1793 m2_huge grown 0.28, minus m2_huge, and allm2; m2_huge at 1789; tech:4651 met2.3b) | Part (mr:1149 m2.3ab) | met2 at 0.28 um or more from the huge metal but under 0.28 um from the attached part of a feature is held only to 0.14 um (the manual's text covers it; r820 ... |
| m2.3b | Min. spacing of huge_met2 to metal2 excluding features checked by ... | Full (tech:4651 met2.3b; tech:4653 met2.3b) | Full (mr:1149 m2.3ab) | – |
| m2.4 | Via must be enclosed by Met2 by at least … | Part (tech:3564 closing 0.06 then opening 0.26 merges 2-D clusters of cuts; tech:4634 met2.5 - met2.4) | Full (mr:1166 m2.4; mr:1170 m2.4_a) | – |
| m2.5 | Via must be enclosed by Met2 on one of two adjacent sides by at least ... | Full (tech:4634 met2.5 - met2.4) | Full (mr:1178 m2.5) | – |
| m2.6 | Min metal2 area | Full (tech:4646 met2.6) | Full (mr:1154 m2.6) | – |
| m2.7 | Min area of metal2 holes | Full (tech:4657 met2.7; tech:1774) | Part (mr:1155 m2.7) | – |
| via2.1a | Min and max L and W of via2 (except for rule via2.1b/1c/1d/1e/1f) | Part (tech:4668 via2.1a + 2 * via2.4; tech:3591 closing 0.12 then opening 0.28 merges 2-D clusters of cuts) | Full (mr:1201 via2.1a; mr:1205 via2.1a_a; mr:1209 via2.1a_b) | – |
| via2.2 | Spacing of via2 to via2 | Part (tech:4670 via2.2 - 2 * via2.4; tech:3591 closing 0.12 then opening 0.28 merges 2-D clusters of cuts) | Full (mr:1213 via2.2) | – |
| via2.3 | Only min. square via2s are allowed except die seal ring where via2s ... | Part (tech:4668 via2.1a + 2 * via2.4; tech:3591 closing 0.12 then opening 0.28 merges 2-D clusters of cuts) | Full (mr:1201 via2.1a; mr:1205 via2.1a_a; mr:1209 via2.1a_b) | – |
| via2.4 | Via2 must be enclosed by Met2 by at least … | Part (tech:3591 closing 0.12 then opening 0.28 merges 2-D clusters of cuts; tech:4672 via2.4a - via2.4) | Full (mr:1233 via2.4; mr:1237 via2.4_a) | – |
| via2.5 | Via2 must be enclosed by Met2 on one of two adjacent sides by at ... | Full (tech:4672 via2.4a - via2.4) | Full (mr:1239 via2.5) | – |
| m3.1 | Width of metal 3 | Full (tech:4682 met3.1) | Full (mr:1253 m3.1) | – |
| m3.2 | Spacing of metal 3 to metal 3 | Full (tech:4683 met3.2) | Full (mr:1259 m3.2; mr:1267 m3.3cd) | – |
| m3.3c | Min. spacing of features attached to or extending from huge_met3 for ... | Part (tech:4694 met3.3c; tech:1802) | Part (mr:1255 huge_m3; mr:1267 m3.3cd) | an attached feature's first 0.4 um against met3 more than 0.4 um from the huge shape (corner/diagonal cases), held at 0.3 only; errors.csv r866 has the same ... |
| m3.3d | Min. spacing of huge_met3 to metal3 excluding features checked by ... | Full (tech:4689 met3.3d) | Full (mr:1267 m3.3cd) | – |
| m3.4 | Via2 must be enclosed by Met3 by at least … | Full (tech:4674 met3.4; tech:3591 0.04 + 0.025 = 0.065) | Full (mr:1275 m3.4; mr:1279 m3.4_a) | – |
| m3.6 | Min area of metal3 | Full (tech:4684 met3.6) | Full (mr:1281 m3.6) | – |
| via3.1 | Min and max L and W of via3 (except for rule via3.1a) | Part (tech:4703 via3.1 + 2 * via3.4; tech:4908 via3.1 + 2 * via3.4; tech:3616 3620) | Full (mr:1299 via3.1; mr:1303 via3.1_a; mr:1310 via3.1_b) | – |
| via3.2 | Spacing of via3 to via3 | Part (tech:4704 via3.2 - 2 * via3.4; tech:4909 via3.2 - 2 * via3.4; tech:3620 grow 40 shrink 40 shrink 160 grow 160 or via3base; ...) | Full (mr:1312 via3.2) | – |
| via3.3 | Only min. square via3s are allowed except die seal ring where via3s ... | Part (tech:4703 via3.1 + 2 * via3.4) | Full (mr:1299 via3.1; mr:1303 via3.1_a; mr:1310 via3.1_b) | – |
| via3.4 | Via3 must be enclosed by Met3 by at least … | Part (tech:4705 via3.5 - via3.4; tech:3616; tech:4895 capm.4 - via3.4; ...) | Full (mr:1316 via3.4; mr:1320 via3.4_a) | – |
| via3.5 | Via3 must be enclosed by Met3 on one of two adjacent sides by at ... | Full (tech:4705 via3.5 - via3.4) | Full (mr:1331 via3.5) | – |
| m4.1 | Min width of met4 | Full (tech:4718 met4.1) | Full (mr:1339 m4.1) | – |
| m4.2 | Min spacing between two met4 | Full (tech:4719 met4.2) | Full (mr:1345 m4.2; mr:1355 m4.5ab) | – |
| m4.3 | via3 must be enclosed by met4 by atleast | Part (tech:4707 met4.3 - via3.4; tech:4910 met4.3 - via3.4) | Full (mr:1363 m4.3; mr:1367 m4.3_a) | – |
| m4.4a | Min area of met4 | Full (tech:4720 met4.4a) | Full (mr:1350 m4.4a) | – |
| m4.5a | Min. spacing of features attached to or extending from huge_met4 for ... | Part (tech:4730 met4.5a; tech:1811) | Part (mr:1341 huge_m4; mr:1355 m4.5ab) | an attached feature's first 0.4 um against met4 more than 0.4 um from the huge shape (corner/diagonal cases), held at 0.3 only; errors.csv r884 has the same ... |
| m4.5b | Min. spacing of huge_met4 to metal4 excluding features checked by ... | Full (tech:4725 met4.5b) | Full (mr:1355 m4.5ab) | – |
| m5.1 | Min width of met5 | Full (tech:4749 met5.1) | Full (mr:1427 m5.1) | – |
| m5.2 | Min spacing between two met5 | Full (tech:4750 met5.2) | Full (mr:1429 m5.2) | – |
| m5.3 | via4 must be enclosed by met5 by atleast | Full (tech:4740 met5.3 - via4.4; tech:3655 0.19 + 0.12 = 0.31) | Full (mr:1431 m5.3; mr:1435 m5.3_a) | – |
| m5.4 | Min area of met5 (For all flows except SKY130PIR\*/SKY130PF\*, the rule ... | Full (tech:4751 met5.4) | Full (mr:1442 m5.4) | – |
| via4.1 | Min and max L and W of via4 | Part (tech:4738 via4.1 + 2 * via4.4; tech:3655 3659) | Full (mr:1385 via4.1; mr:1389 via4.1_a; mr:1394 via4.1_b) | – |
| via4.2 | Spacing of via4 to via4 | Part (tech:4739 via4.2 - 2 * via4.4; tech:3659 grow 210 shrink 210 shrink 590 grow 590 or via4base) | Full (mr:1401 via4.2) | – |
| via4.3 | Only min. square via4s are allowed except die seal ring where via4s ... | Part (tech:4738 via4.1 + 2 * via4.4) | Full (mr:1385 via4.1; mr:1389 via4.1_a; mr:1394 via4.1_b) | – |
| via4.4 | Via4 must be enclosed by Met4 by at least … | None | Full (mr:1418 via4.4; mr:1422 via4.4_a) | – |

## Appendix B: GF180MCU

Every rule of the design manual's tables of the layers that Ledare draws that
applies (162), with where GF180MCU's deck checks it, by its rule deck's file and
line and its output.

| Rule | The deck | What it doesn't check |
| -- | -- | -- |
| GRID | Full (geom.rb:26 <layer>\_OFFGRID; geom.rb:251 DBU) | – |
| OFFGRID | Full (geom.rb:26 <layer>\_OFFGRID) | – |
| ACUTE | Full (geom.rb:29 <layer>\_ACUTE) | – |
| NW.1a | Full (nwell.rb:37 NW.1a_LV) | – |
| NW.2a | Full (nwell.rb:72 NW.2a_LV) | – |
| NW.2b | Full (nwell.rb:89 NW.2b_LV) | – |
| DF.1a | Full (comp.rb:29 DF.1a_LV) | – |
| DF.2a | Full (comp.rb:79 DF.2a_LV) | – |
| DF.2b | Full (comp.rb:112 DF.2b) | – |
| DF.3a | Full (comp.rb:128 DF.3a_LV) | – |
| DF.3b | Full (comp.rb:165 DF.3b; comp.rb:128 DF.3a_LV; nplus.rb:107 NP.3d; ...) | – |
| DF.4c | Full (comp.rb:277 DF.4c_LV) | – |
| DF.4d | Full (comp.rb:316 DF.4d_LV) | – |
| DF.6 | Part (comp.rb:414 DF.6_LV) | a gate with no source/drain overhang because its Poly2 runs off the COMP's end |
| DF.9 | Full (comp.rb:512 DF.9) | – |
| DF.10 | Full (comp.rb:525 DF.10) | – |
| DF.11 | Part (comp.rb:539 DF.11) | a butting edge under 0.3 um from a jogged Nplus/Pplus boundary across a COMP at least 0.3 um wide |
| DF.12 | Full (comp.rb:553 DF.12) | – |
| DF.13 | Part (comp.rb:578 DF.13_LV) | PCOMP 20 to 21.65 um from the nearest n-tap in directions between the axes and diagonals |
| DF.14 | Full (comp.rb:626 DF.14_LV) | – |
| DF.16 | Full (comp.rb:681 DF.16_LV) | – |
| DF.17 | Full (comp.rb:727 DF.17_LV) | – |
| PL.1 | Full (poly2.rb:39 PL.1_LV) | – |
| PL.2 | Full (poly2.rb:65 PL.2_LV) | – |
| PL.3a | Full (poly2.rb:87 PL.3a) | – |
| PL.3b | None | not coded (guideline) |
| PL.4 | Full (poly2.rb:100 PL.4_LV; comp.rb:414 DF.6_LV; poly2.rb:142 PL.6) | – |
| PL.5a | Full (poly2.rb:112 PL.5a_LV) | – |
| PL.5b | Full (poly2.rb:126 PL.5b_LV) | – |
| PL.6 | Part (poly2.rb:142 PL.6) | Poly2 bends on COMP within 0.1 um of the COMP edge |
| PL.7 | Full (poly2.rb:151 PL.7_LV) | – |
| PL.10 | None | not coded (current density) |
| NP.1 | Full (nplus.rb:44 NP.1) | – |
| NP.2 | Full (nplus.rb:50 NP.2) | – |
| NP.3a | Part (nplus.rb:59 NP.3a) | Nplus of a butted junction: its space to other PCOMP in an Nwell |
| NP.3c.I | Part (nplus.rb:89 NP.3ci) | Nplus of a butted junction: its space to PCOMP near an Nwell |
| NP.3c.II | Part (nplus.rb:99 NP.3cii) | Nplus of a butted junction: its space to substrate PCOMP |
| NP.3d | Full (nplus.rb:107 NP.3d; comp.rb:553 DF.12) | – |
| NP.3e | Full (nplus.rb:113 NP.3e) | – |
| NP.4a | Full (nplus.rb:119 NP.4a) | – |
| NP.4b | Full (nplus.rb:127 NP.4b) | – |
| NP.5a | Full (nplus.rb:137 NP.5a) | – |
| NP.5b | Full (nplus.rb:148 NP.5b) | – |
| NP.5d.I | Part (nplus.rb:186 NP.5di) | n-tap Nplus extension of 0.02-0.16 um that brings the Nplus within 0.43 um of the Nwell edge while the COMP is 0.43 um or more inside |
| NP.5d.II | Full (nplus.rb:199 NP.5dii) | – |
| NP.6 | Full (nplus.rb:210 NP.6) | – |
| NP.7 | Full (nplus.rb:216 NP.7) | – |
| NP.8a | Full (nplus.rb:222 NP.8a) | – |
| NP.8b | Full (nplus.rb:228 NP.8b) | – |
| NP.11 | Full (nplus.rb:255 NP.11) | – |
| NP.12 | Full (nplus.rb:271 NP.12) | – |
| PP.1 | Full (pplus.rb:44 PP.1) | – |
| PP.2 | Full (pplus.rb:50 PP.2) | – |
| PP.3a | Part (pplus.rb:58 PP.3a) | Pplus of a butted junction: its space to NCOMP outside Nwell |
| PP.3c.I | Part (pplus.rb:87 PP.3ci) | Pplus of a butted junction: its space to n-taps |
| PP.3c.II | Part (pplus.rb:97 PP.3cii) | Pplus wholly outside the Nwell within 0.16 um of an n-tap 0.12-0.16 um inside it; Pplus of a butted junction |
| PP.3d | Full (pplus.rb:105 PP.3d; comp.rb:553 DF.12) | – |
| PP.3e | Full (pplus.rb:111 PP.3e) | – |
| PP.4a | Full (pplus.rb:117 PP.4a) | – |
| PP.4b | Full (pplus.rb:125 PP.4b) | – |
| PP.5a | Full (pplus.rb:135 PP.5a) | – |
| PP.5b | Full (pplus.rb:146 PP.5b) | – |
| PP.5d.I | Full (pplus.rb:186 PP.5di) | – |
| PP.5d.II | Part (pplus.rb:196 PP.5dii) | substrate-tap Pplus extension of 0.02-0.16 um that brings the Pplus within 0.43 um of an Nwell while the COMP is 0.43 um or more away |
| PP.6 | Full (pplus.rb:208 PP.6) | – |
| PP.7 | Full (pplus.rb:214 PP.7) | – |
| PP.8a | Full (pplus.rb:220 PP.8a) | – |
| PP.8b | Full (pplus.rb:226 PP.8b) | – |
| PP.9 | Full (pplus.rb:234 PP.9) | – |
| PP.11 | Full (pplus.rb:253 PP.11) | – |
| PP.12 | Full (pplus.rb:268 PP.12) | – |
| SB.1 | Full (sab.rb:39 SB.1) | – |
| SB.2 | Full (sab.rb:45 SB.2) | – |
| SB.3 | Full (sab.rb:52 SB.3) | – |
| SB.4 | Full (sab.rb:59 SB.4) | – |
| SB.5a | Part (sab.rb:66 SB.5a) | a resistor's SAB within 0.3 um of a neighbouring resistor's Poly2 (end-to-end resistors); PRES.4 and HRES.5 leave such Poly2 out too |
| SB.5b | Full (sab.rb:73 SB.5b) | – |
| SB.8 | Full (sab.rb:91 SB.8) | – |
| SB.9 | Part (sab.rb:97 SB.9; pres.rb:73 PRES.6; hres.rb:109 HRES.9) | a SAB narrower than a PRES's Poly2 (on either side) or than an HRES's (on both sides) |
| SB.10 | Full (sab.rb:103 SB.10) | – |
| SB.12 | Full (sab.rb:116 SB.12) | – |
| SB.13 | Full (sab.rb:123 SB.13) | – |
| SB.15a | Full (sab.rb:153 SB.15a; nplus.rb:216 NP.7; pplus.rb:214 PP.7) | – |
| SB.15b | Full (sab.rb:163 SB.15b) | – |
| SB.16 | Full (sab.rb:174 SB.16) | – |
| CO.1 | Full (contact.rb:25 CO.1) | – |
| CO.2a | Full (contact.rb:32 CO.2a) | – |
| CO.2b | Part (contact.rb:55 CO.2b) | a 4x4 contact block joined to a narrow row of contacts at array pitch |
| CO.3 | Full (contact.rb:66 CO.3) | – |
| CO.4 | Full (contact.rb:81 CO.4) | – |
| CO.5a | Full (contact.rb:96 CO.5a) | – |
| CO.5b | Full (contact.rb:111 CO.5b) | – |
| CO.6 | Full (contact.rb:125 CO.6) | – |
| CO.6.I | Full (contact.rb:145 CO.6a) | – |
| CO.6.II | Full (contact.rb:175 CO.6b) | – |
| CO.6.III | None | not coded (guideline) |
| CO.7 | Full (contact.rb:196 CO.7) | – |
| CO.8 | Full (contact.rb:205 CO.8) | – |
| CO.9 | Full (contact.rb:215 CO.9) | – |
| CO.10 | Full (contact.rb:225 CO.10) | – |
| CO.11 | Full (contact.rb:235 CO.11) | – |
| Mn.1 | Full (metal.rb:37 M1.1; metal.rb:43) | – |
| Mn.2a | Full (metal.rb:49 M1.2a) | – |
| Mn.2b | Full (metal.rb:60 M1.2b) | – |
| Mn.3 | Full (metal.rb:66 M1.3) | – |
| Vn.1 | Full (via.rb:27 V1.1) | – |
| Vn.2a | Full (via.rb:35 V1.2a) | – |
| Vn.2b | Part (via.rb:49 V1.2b) | a 4x4 via block joined to a narrow row; diagonal spaces in staggered arrays |
| Vn.3 | Full (via.rb:73 V1.3a; via.rb:86 V2.3b) | – |
| Vn.3.i | Full (via.rb:104 V1.3c) | – |
| Vn.3.ii | Full (via.rb:127 V1.3d) | – |
| Vn.3.iii | None | not coded (guideline) |
| Vn.4 | Full (via.rb:148 V1.4a) | – |
| Vn.4.i | Full (via.rb:165 V1.4b) | – |
| Vn.4.ii | Full (via.rb:186 V1.4c) | – |
| Vn.4.iii | None | not coded (guideline) |
| MT.1 | Full (metaltop.rb:64 MT.1) | – |
| MT.2a | Full (metaltop.rb:70 MT.2a) | – |
| MT.2b | Part (metaltop.rb:77 MT.2b) | space 0.46-0.60 um to a Metal5 plate over 10x10 um that has any edge under 10 um |
| MT.4 | Full (metaltop.rb:84 MT.4) | – |
| PRES.1 | Full (pres.rb:35 PRES.1) | – |
| PRES.2 | Full (pres.rb:41 PRES.2) | – |
| PRES.3 | Full (pres.rb:49 PRES.3) | – |
| PRES.4 | Part (pres.rb:57 PRES.4) | PRES within 0.6 um of an HRES or of other SAB-covered Poly2 |
| PRES.5 | Full (pres.rb:65 PRES.5) | – |
| PRES.6 | Part (pres.rb:73 PRES.6) | SAB narrower than a PRES's Poly2 |
| PRES.7 | Full (pres.rb:81 PRES.7) | – |
| PRES.8 | None | not coded (current density) |
| PRES.9a | Part (pres.rb:94 PRES.9a) | a PRES missing its RES_MK (LVS's to catch) |
| PRES.9b | Full (pres.rb:107 PRES.9b) | – |
| HRES.1 | Full (hres.rb:38 HRES.1) | – |
| HRES.2 | Full (hres.rb:44 HRES.2) | – |
| HRES.3 | Full (hres.rb:50 HRES.3) | – |
| HRES.4 | Full (hres.rb:58 HRES.4) | – |
| HRES.5 | Part (hres.rb:66 HRES.5) | RESISTOR within 0.3 um of (or over) a PRES or other SAB-covered Poly2; unrelated Poly2 inside RESISTOR |
| HRES.6 | Full (hres.rb:74 HRES.6) | – |
| HRES.7 | Full (hres.rb:86 HRES.7) | – |
| HRES.8 | Full (hres.rb:95 HRES.8) | – |
| HRES.9 | Part (hres.rb:109 HRES.9) | SAB narrower than an HRES's Poly2 on both sides |
| HRES.10 | Full (hres.rb:123 HRES.10) | – |
| HRES.11 | None | not coded (current density) |
| HRES.12a | Part (hres.rb:137 HRES.12a) | an HRES missing its RES_MK (LVS's to catch) |
| HRES.12b | Full (hres.rb:150 HRES.12b) | – |
| MIMTM.1 | Full (mim_b.rb:39 MIMTM.1) | – |
| MIMTM.2 | Full (mim_b.rb:51 MIMTM.2) | – |
| MIMTM.3 | Full (mim_b.rb:64 MIMTM.3) | – |
| MIMTM.4 | Full (mim_b.rb:75 MIMTM.4) | – |
| MIMTM.5 | Full (mim_b.rb:83 MIMTM.5) | – |
| MIMTM.6 | Full (mim_b.rb:90 MIMTM.6) | – |
| MIMTM.7 | Full (mim_b.rb:96 MIMTM.7) | – |
| MIMTM.8a | Full (mim_b.rb:102 MIMTM.8a) | – |
| MIMTM.8b | Full (mim_b.rb:109 MIMTM.8b) | – |
| MIMTM.9 | Full (mim_b.rb:116 MIMTM.9) | – |
| MIMTM.10a | Part (mim_b.rb:123 MIMTM.10) | Via3 under the Metal4 bottom plate outside the FuseTop footprint |
| MIMTM.10b | Part (mim_b.rb:123 MIMTM.10) | the bottom plate reached by Via3 outside the FuseTop footprint |
| MIMTM.11 | Full (mim_b.rb:144 MIMTM.11) | – |
| G.MIMTM | None | not coded (guideline: no sensitive matched circuitry under a MIM) |
| DE.1 | None | not coded (guideline) |
| DE.2 | Full (dummy_exclude.rb:35 DE.2) | – |
| DE.3c | Full (dummy_exclude.rb:44 DE.3) | – |
| DE.3d | Full (dummy_exclude.rb:44 DE.3) | – |
| DE.4 | Full (dummy_exclude.rb:53 DE.4) | – |
