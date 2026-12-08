<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: two rows' joins on one wire share a via at any offset

Status: proposed on 2026-12-06, and its first two choices [decided](#decided) by
the user on that day and the third on 2026-12-07; on that day the user also
decided which construction [the lowering](#the-lowering) takes, the turn's graph
drawn as one region, which step 2 builds. All steps are built. Steps 1 and 2
(#247, #254); step 3, a diagram's gate straps reach (#266); step 4, a diagram's
contacts reach, but for those that the [decision](#decided) excepts, qualified
by [Two rows' drains on a piece](#two-rows-drains-on-a-piece) (#270); and step
5, the hand-off a space past the figures, in a second pass that holds the run's
stops across and keeps the via of the join whose own via the shared one is drawn
as (#272; [Which join keeps the via](#which-join-keeps-the-via),
[Steps](#steps), 5). Steps 1 to 4 move no layout that draws today; step 5 draws
a pair in the margin on one via, and the wire's and its columns' pins where the
lowering puts the track, as the user decided on 2026-12-07 ([Decided](#decided),
3); it moved none of this repository's blocks. The figures are of main
`11413a0ae`, from probes run by hand through the lowering's end-to-end fixtures
([What was measured](#what-was-measured)). Done: the [follow-up](#follow-up) of
2026-12-07 replaced step 3's order beyond the turn, both passes' rules for which
join keeps the via and the condition that the wire keep a run, by one
construction and one rule of the wire's stops, as the user decided that day.

A wire that takes a gate strap of the row above and one of the row below,
`wire("a", a_pin, gate(pmos, "a"), gate(nmos, "a"))`, draws where the two straps
stand one above the other, and where they stand far apart. Between the two it
fails: the straps are too far off for one via and too near for two
([stick_format.md](../../stick_format.md#wires-and-joins)). How far apart they
stand is nothing that the diagram writes. It follows from the devices' fingers
and sizes and from the PDK.

This proposal draws that wire wherever two vias don't fit, for the pairs that it
[takes](#which-pairs-it-takes), and in its last step a little past that. There
the two joins share one via, which stays at one of them, and the other join
reaches it by a short piece of its escape's metal along the track. A diagram's
text doesn't change, and no word is added.

## Why

A downstream ADC's latch has a 2-finger NMOS under a 4-finger PMOS. The wire of
each output takes both rows' gates, and gf180mcuD places the two straps 0.49 um
apart. The expansion refuses the wire and says to give each row's gates a track
of its own, joined by the net's column. The inverter wrote that form before
facing gate straps shared a via, and it made gf180mcuD's cells 0.295 um taller.

What the same text does today, by how far apart the two straps stand across, on
`gates_offset.stk` with a wire on metal 2, sampled every 10 nm
([Where two vias draw](#where-two-vias-draw)):

| PDK, devices | Refused by the expansion | Refused by the lowering | First sampled draw, two vias |
| -- | -- | -- | -- |
| gf180mcuD, neither row's devices matched | 10 to 510 nm | 520 nm | 530 nm |
| gf180mcuD, both rows' devices matched | 10 to 510 nm | 520 to 720 nm | 730 nm |
| sky130A, either | 10 to 390 nm | none | 400 nm |

At 0 nm all three draw, on one shared via.

An author meets this as a failure that depends on a number they never wrote:

- **One sweep point of many fails.** A change of a device's length or fingers
  moves a strap by a fraction of a micron.
- **One PDK of two fails.** The band is 510 nm wide on gf180mcuD and 390 nm on
  sky130A, and matched devices widen it to 720 nm on gf180mcuD alone.
- **The remedy changes the diagram's rows.** A track for each row is another row
  of the diagram, so a block that meets the band on one PDK writes its tracks
  under a condition, and its cell is a track taller there.

A stick diagram says what joins what, and the lowering finds the places
([stick_format.md](../../stick_format.md#what-a-stick-diagram-does-not-say)).
Here the author has to learn a rule of the vias to write the topology.

## What

**Two rows' gate straps of one net on one wire, with no column of the wire
written between their joins, are joined on that wire's track whatever their
offset,** where they are a pair that the rule [takes](#which-pairs-it-takes).
The same holds of two rows' contacts, but for those that the
[decision](#decided) keeps on today's rule.

```
        aligned               reaching                    a via each

  upper   ▒▒                 upper       ▒▒           upper         ▒▒
          │                              │                          │
  m2  ════●════              m2  ════════●════        m2  ════●═════●════
          │                         ┌────┘                    │
  lower   ▒▒                 lower  ▒▒                lower   ▒▒

            one via               one via, at one join,        as today
      as today              and a piece along the
                            track on the escapes'
                            metal
```

### Where each form holds

The expansion judges a pair by its two windows, as it does today
(expansion/facing.rs). Each join's via can stand in its window shrunk by half an
escape at each side. From those two ranges it has two figures: whether the
ranges meet, and the farthest apart that the two points can stand, `most`.

- **Aligned,** where the two ranges meet: one via stands on both, as today.
  Nothing of this proposal changes it.
- **Reaching,** where they don't meet and `most` is under the hand-off, of a
  pair that the rule takes: one via, which stays at one of the two joins, and
  the other join's escape joined to it along the track. The rule takes such
  pairs in two passes: under what two vias need (steps 3 and 4), and from it to
  the hand-off, what two vias need and the escapes' metal's space more, among
  the joins that the first leaves sharing no via (step 5).
- **A via each,** where `most` is at least the hand-off, and where it is under
  it of a pair that the rule doesn't take: under what two vias need the
  expansion refuses such a pair, as today; from it on the pair takes a via each,
  and the lowering judges the two vias.

**What two vias need** is the expansion's own bound, as step 1 makes it: the
larger of the cut's size and space, and half of each via's least pad and the
escapes' metal's space. A via's least pad is a matched device's where that
join's own contact is marked and the descriptor gives a matched enclosure of the
cut by the escapes' metal. For a wire on metal 2:

| Two joins | What two vias need |
| -- | -- |
| gf180mcuD, both marked | 260 + 2 × 120 + 230 = 730 nm |
| gf180mcuD, one marked | (500 + 260) / 2 + 230 = 610 nm |
| gf180mcuD, neither | 260 + 260 = 520 nm |
| sky130A, either | 150 + 2 × 55 + 140 = 400 nm |

These are least figures of the descriptor, for two pads that the proof keeps a
space apart: the lowering may draw a larger pad and never a smaller. So every
pair under them is one that can't draw with two vias, which the expansion
refuses today or, between 520 nm and the figure, the lowering does. **In steps 3
and 4 the rule takes no pair that draws today, and no layout that draws moves:**
a reaching pair is a drawing where there was none. Step 5's second pass takes
pairs that draw today with a via each, and they draw on one via, as the user
decided ([Decided](#decided), 1 and 3).

Past the figures a few pairs still fail in the lowering, on what the figures
don't give: gf180mcuD's unmatched straps 520 nm apart did, 10 nm short of the
first that drew. The [decision](#decided) to stand the hand-off a space past the
figures closes that, and it takes pairs that draw today, so it is a step of its
own, the last ([Steps](#steps), 5).

A wire more than one metal above the escapes isn't taken until it is qualified
([Open](#open)). What two stacks need there would be the largest over every
metal below the wire's, each pad as wide across as the larger of its two cuts
asks, with the matched enclosure on both metals of the first cut. gf180mcuD's
metal 2 around a matched device's via1 is 260 + 2 × 120 = 500 nm, which with
metal 2's space of 280 nm asks 780 nm, more than metal 1's 730 nm; sky130A's
via4, 800 nm cuts 800 nm apart, asks 1600 nm of a wire on metal 5.

### Which join keeps the via

**Superseded by the [follow-up](#follow-up),** after which the join that is the
wire's first or last stop reaches the other's via, and where both are, or
neither, the lower one reaches the upper one's; no mark, `cuts` or statement
chooses ([stick_format.md](../../stick_format.md#wires-and-joins)). This section
keeps the rule as proposed and as steps 3 to 5 built it.

The via stayed at one of the two joins, by the wire's stops in their order along
the track: the stops as the expansion has them once two written joins of one
placed terminal are one stop and aligned joins share theirs, a column's and an
end's at an edge among them (expansion/run.rs).

- **One of the two was the wire's first or last stop:** it kept its via and the
  other reached. The wire's run on its own metal then spanned what its text
  lists, from its first join to its last, as it does with a via each.
- **Neither was:** the run passed over both whichever kept the via, and the
  upper join kept it, as an aligned via is the upper one's.
- **Both were,** a wire of the two joins alone: it would have had no run, and
  kept today's rule ([below](#which-pairs-it-takes)).

No other stop of the wire stands between the two joins of a pair that the rule
takes ([below](#which-pairs-it-takes)), so these three were all the cases. A pin
that is the wire's piece at an edge, `pin = "left"`, was the piece from that
edge to the first stop that was left once the two joins shared a via: the kept
via where the pair stood next to the edge, and the stop nearer the edge where
one did.

That was of the first pass, under what two vias need. The second pass, past it
and under the hand-off (step 5), kept the reaching join's stop on the run, a
junction that its turn holds across, so the run didn't depend on which join kept
the via, and kept the via of the join whose own via the shared one is drawn as:
the one whose contact is marked where the other's isn't, where the PDK's figure
widens the via, the one whose own `cuts` the other's don't state, and the one
that a `no_end_pads` named by its label where none named the other. Where these
asked for both, the pair kept a via each; where none asked, the three cases
above decided. The lowering chooses the run's height, and with it where the
wire's and its columns' pins stand ([Decided](#decided), 3).

### Which pairs it takes

The candidates are found after today's aligned sharing, among the joins that
share no via. Two joins are candidates of each other where they are placed
terminals of one group of the wire, of one kind and on one layer, the upper
escaping down and the lower up, and their `most` is under what two vias need. A
group is the joins between which no column, free end or rail of the wire is
written, as today (expansion/run.rs); a column written beside both, or in
brackets with them, leaves them in one group.

This is of the first pass, as steps 3 and 4 build it; step 5's second pass takes
candidates past what two vias need and under the hand-off by the same
conditions, among the joins that the first leaves sharing no via
([Steps](#steps), 5).

A pair of candidates reaches where all of these hold. Any other pair keeps what
it has today, which for candidates of the first pass is the refusal, and for
those of the second a via each. That refusal and the record are of two joins
that each take a via of their own, so once the reaching pairs are found they are
judged of the pairs whose two joins still do. A join that reaches is to a third
join what one that shares an aligned via is today: the pair of the two is
neither refused nor recorded.

- **Each is the other's only candidate.** Several lower joins near one upper, or
  the reverse, keep today's rule. A join that shares a via with an aligned one
  is no candidate, so a pair one of whose joins shares a via with a third keeps
  today's rule too.
- **The wire is one metal above the escapes, and each window is one escape
  wide,** so that each via has one place across: what was measured. Step 2 lifts
  either condition if it qualifies it ([Open](#open)).
- **No other stop of the wire stands between the two joins across.** A stop of
  another kind can: a contact of the wire's net between two gate straps, which
  has a via of its own and a pad on the escapes' metal where the piece would
  run. Such a pair keeps today's rule.
- **The wire kept a run,** until the [follow-up](#follow-up) dropped this
  condition and gave a wire of the two joins alone a run from the kept via to
  the reaching join's stop. Once its written joins were resolved to their placed
  terminals and the sharing applied, it still had two distinct stops on its own
  metal at least. A wire whose only two stops were the two joins had no run once
  they were one via, and its run is what `pin = True` exports and what a `width`
  statement of its net on its layer sizes.
- **No column stands in brackets with either join.** A column in brackets stands
  at or between its brackets' vias, and where it stands with one via for two
  isn't said yet. A column written beside both joins, as the latch's
  `wire("op", op_c, gate(n_p, "op"), gate(p_p, "op"))` has, leaves the pair
  taken.
- **Their `cuts` agree:** of the written joins that resolve to the shared via,
  the two joins' and any other that names one of their terminals, none states
  one, one does, or all that do state the same. The shared via takes the one
  stated, as an aligned one does today, where two that differ are refused at
  both joins (expansion/written.rs). A pair with `cuts` that differ keeps
  today's rule.
- **Its images are pairs that reach the same way.** For every symmetry statement
  that maps either join, the two joins map to the two joins of one pair that
  these conditions take, the one that keeps its via to the one that keeps its
  via. A statement that maps a pair's keeping join to a reaching one, of the
  same pair or of another, would ask for the via at two places across. A
  `mirror_y` of four rows maps the wire of one channel to the wire of another
  with the two rows' parts exchanged: the two agree where each pair has its
  wire's first or last stop, as the outer join kept the via in both and, since
  the [follow-up](#follow-up), reaches in both, and not where the upper join
  keeps it. Where this fails of any pair among those that the statements link,
  all of them keep today's rule.

For a statement each of the two joins is the shared via, one point, as two
aligned joins are today: a symmetry statement's point, and the via that a join's
label names, by every written join that resolves to it. The symmetry pass pairs
the nodes that joins make by their placed terminals (expansion/symmetry.rs),
which gives it no turn. Where the construction has a node at the reaching join's
escape's turn, step 3 gives it its place, that join's terminal's across and the
wire's height, and pairs it with its image's.

Two things still fail for a pair that the rule takes. Another net's escape that
must cross the track between the two straps meets the piece, as it would meet a
`strap` there; of a pair of the first pass the failure names the piece and says
what to write: order the tracks so that the other net's track is on its own
row's side, or give each row a track. A pair of the second pass keeps a via each
instead, which the lowering judges, as before the step. And where either
terminal is marked, the one via takes the descriptor's matched enclosure on each
metal of its first cut that the descriptor gives one for; where that widens its
pad on the wire's metal, as on gf180mcuD and not on sky130A, a neighbouring wire
has to clear it.

### Why the diagram doesn't write the piece

- **The author has nothing to add.** At each offset there is one sensible
  drawing, and the offset isn't in the text. A word for the piece would be
  written on one PDK and not the other, and at some points of a sweep.
- **The choice that is the author's is already theirs.** One track or two is
  written as the diagram's rows, and stays so.
- **The three forms are the PDK's via rules, not the language's.** The language
  says that a wire joins what it lists on its track. The
  [routing decision](../../internal/decisions/routing.md) "Two rows' contacts,
  or two rows' gate straps, that face each other on one wire share one via, ..."
  rejected a word for the aligned case on the same ground: facing joins share a
  via already.

### What it removes, and what stays

A pair that the rule takes no longer meets the refusal of two vias, and from
step 5 one in the margin draws on one via. Of a pair that takes a via each, past
the hand-off or in the margin where the rule doesn't take it, the lowering still
checks the geometry that it draws, and says the note that it has today where a
recorded pair has a matching failure of separation.

The code that covers the difference between the expansion's figures and the
lowering's stays, because other pairs still need it:

- **The band's refusal** (`Facing::TooNear`) stays for the pairs that the rule
  doesn't take, the contacts that the [decision](#decided) excepts among them.
- **The record and the mark** behind that note (`Expanded.apart`,
  `Lack.unseparated`, and their readers in failure_words.rs and diagram.py) stay
  for the pairs whose two joins still take a via each, after aligned and
  reaching sharing. The expansion records no pair that reaches, and none of a
  join that reaches with a third.

The record and the mark can go only once nothing reads them: every excepted kind
of pair taken or given other words, and the failures past the figures explained
another way. That is a change of its own, not a step of this proposal. So the
proposal adds a form and removes none; what it removes is the band, for the
pairs that it takes.

## What was measured

### Where two vias draw

The table under [Why](#why) is a scan of `gates_offset.stk`
(ledare/layout/stick/expansion/testdata), on the block that `gates_block` of
ledare/layout/draw/lowering_cases makes, on both PDKs, the upper spacer at 500
nm and the lower one stepped so that the two straps stand 0 to 1000 nm apart in
steps of 10 nm, to one side alone, each case expanded and lowered by the
production path. Its windows are one escape wide, so each via has one place
across, and its wire is on metal 2.

It has two variants (`gates_block`). In the one that the table calls matched,
the net of the gates is stated resistance-critical and its devices are
diode-connected, so that the rows mark both straps as a matched device's. In the
other the devices' drains are on another net. So the two differ in their nets as
well as in the mark, and no case had one row marked and the other not.

- **Both rows marked, gf180mcuD:** the first sampled draw is at 730 nm, which is
  the descriptor's figure. Its via1 is 260 nm, a matched device's metal 1
  encloses it by 120 nm (`signoff.matched_cuts`), and metal 1's space is 230 nm:
  260 + 2 × 120 + 230 = 730 nm. The expansion's bound today is 520 nm, from the
  cuts' size and space, so straps 520 to 720 nm apart reach the lowering and
  fail there.
- **Neither marked, gf180mcuD:** the first sampled draw is at 530 nm. The cuts'
  size and space ask 520 nm, and at 520 nm the lowering's first reported failure
  is not of the two vias: the upper join's via pad and the lower row's own strap
  metal face each other across a gap that nothing fills. No figure of the vias
  gives that.
- **sky130A,** both variants: the first sampled draw is at 400 nm, which is the
  expansion's bound. Its matched figure is of li around mcon, the contact below
  metal 1, not of the via above it.

### A turn, as the graph can already say it

The routing graph has junctions and segments left and right, so a turn and a
piece need nothing new in it. A throwaway change to the expansion made them for
each pair that it refuses, in place of the refusal, keeping the upper join's
access and making none for the lower. Fourteen placements got a turn: five on
gf180mcuD and two on sky130A, each in both variants. A placement is the two
spacers' lengths, and the two straps stand half their difference apart.

| Placement | Result | What the lowering said first |
| -- | -- | -- |
| gf180mcuD, 490 nm, the upper spacer 1480 nm and the lower 500 nm, neither marked | Drawn | An L on metal 1 under one via |
| gf180mcuD, 490 nm, the upper spacer 500 nm and the lower 1480 nm, neither marked | Refused | The via's pad and a fill at the piece face each other 190 nm apart, and nothing fills the gap |
| gf180mcuD, 490 nm, both marked, the spacers either way | Refused | The lower escape and the via's pad lack a proven separation |
| gf180mcuD, 250 and 450 nm; sky130A, 90 and 250 nm; gf180mcuD, 90 nm, both marked | Refused | The two escapes lack a proven separation |
| gf180mcuD, 90 nm, neither marked | Refused | Contradiction: the piece's run can't meet metal 1's least area |

One of the fourteen drew, and it was not run through DRC. Three things stand
behind the refusals:

- **Nothing makes the two escapes one conductor.** The proof takes two shapes as
  one where they are one object's, where they meet at one node of the graph, or
  by one of its rules of native metal (passes/proofs.rs, `one_conductor`). The
  two escapes meet different nodes and fall under none, so it holds them a space
  apart, though the piece covers all that lies between them.
- **The pad is taller than the piece.** A via's pad, of two cuts, reaches above
  and below the piece, and the lower escape faces it across a notch. One of the
  two placements at 490 nm lowered, and the other reported the pad and a fill at
  the piece with a gap between them. What closed the notch in the first was not
  looked at.
- **Least area is of the piece's straight run and its end pads,** without the
  escape that leaves it at a right angle.

The two placements at 490 nm are the two spacers' lengths swapped, which puts
the lower strap on the other side of the upper. That is a difference by
direction as observed; a fixture reflected as a whole was not run.

### Which layouts move

None in steps 1 to 4: every block of this repository draws today, the rule takes
no pair that draws, and those steps hold every block's goldens unchanged.

Step 5 takes pairs that draw. The expansion records each pair of two rows' joins
that takes a via each, of those that it judges (`Expanded.apart`), with the
farthest apart that their two vias can stand. Of the 47 expansion goldens of
this repository's blocks, one holds any: the folded cascode on gf180mcuD, 18
records, all of `vdd` contacts, the least of those figures 3745 nm, far past a
space more than any figure above. The record leaves out a pair one of whose vias
a third join shares, so it is no census of every pair. The expansion's own
fixtures hold nearer pairs. Built, step 5 changed none of the 47 expansion
goldens and none of the blocks' 31 layout goldens, which drew from
byte-identical expansions (2026-12-07).

### What the expansion can read

- **The matched enclosure:** the descriptor's `signoff.matched_cuts`, which the
  expansion's `PdkLayers` can read as it reads the cuts' size and space
  (frontend/facts.rs). The lowering reads the same figure through
  `Tech::matched_enclosure`.
- **Whether a contact's metal is drawn as a matched device's:**
  `Contact.matched` of the placed rows (rows/placed.proto). It is a mark of the
  placed metal, not of the schematic: a head that merges several devices' metal
  has it where any of them does, a device that a `no_matched_enclosures`
  statement names lacks it, and no device has it on a PDK that gives no matched
  figures.
- **A matched group's members:** the front end's `Facts`.

### Two rows' drains on a piece

Step 4's qualification, on 2026-12-07, before the rule took contacts: the
fixture `drains_reached` of framework_tests/private, two NMOS of one finger 2 um
wide, MA's row over MB's, their sources and drains facing each other, whose
drains of `out` its diagram's wire takes, the upper drain reaching the lower
one's via. A use drives 100 uA into `out`, the two gates at the supply, its
lifetime at 125 °C. Three placements on each PDK by the two lengths: the drains
250 nm apart on gf180mcuD and 150 nm on sky130A, a short piece; 500 and 375 nm,
a long one; and 800 and 600 nm, a via each. Each signs off by finish, DRC, LVS,
matching and the electromigration check.

The extraction's resistance from each drain to the pin of `out`, by the
extracted resistors, the other drain open: the whole path, through the drain's
contacts, its escape, the joint or a via of its own, the wire's run on m2 and
the column. MA, the upper drain, is the same device in all three placements and
reaches in the first two, where MB keeps the via:

| PDK | Drain | A via each | Short piece | Long piece |
| -- | -- | -- | -- | -- |
| gf180mcuD | MA, reaching | 6.84 Ω | 6.97 Ω | 6.98 Ω |
| gf180mcuD | MB, keeping | 6.97 Ω | 7.02 Ω | 9.26 Ω |
| sky130A | MA, reaching | 37.27 Ω | 37.51 Ω | 37.68 Ω |
| sky130A | MB, keeping | 37.44 Ω | 37.31 Ω | 37.30 Ω |

The placements differ in more than the piece: MB's length moves its drain, and
with it the kept via's place and the m2 run from the column. So the differences
are of whole paths: MA's is 0.13 and 0.14 Ω longer than with a via of its own on
gf180mcuD, 1.9 and 2.1%, and 0.24 and 0.41 Ω on sky130A, 0.6 and 1.1%, while
MB's, which no piece joins, measures 6.97, 7.02 and 9.26 Ω on gf180mcuD. Magic
leaves each net reduced to its terminals, so the extraction doesn't part the
piece from the rest of the path.

Of the drawn metal, the length that the reach adds to MA's path runs along the
track from the reaching escape's edge to the kept via's nearest cut, on m1 at
least as wide as the escape, the piece's and the region's and pad's beside it: 5
and 255 nm on gf180mcuD, short and long, and 0 and 70 nm on sky130A, whose short
placement stands a cut over the reaching escape. That is at most 1.1 squares of
the escape's width, 0.10 Ω at gf180mcuD's 0.090 Ω a square and 0.06 Ω at
sky130A's 0.125 Ω. The piece's drawn rectangle is longer, 515 by 140 nm in
sky130A's long placement, as it runs from the turn into the kept via's pad.

The electromigration check holds the one via, which carries both drains' 100 uA
through its two cuts: 0.050 mA a cut on gf180mcuD, 0.28 of via1's 0.18 mA at 125
°C, GF180MCU's figure, and 0.052 mA a cut on sky130A, 0.48 of 0.108 mA, Ledare's
estimate at 125 °C, GF180MCU's derating with temperature applied to SKY130's
figure at 90 °C (`estimated_electromigration_at_125c`). With a via each, the
busier via holds 0.22 and 0.43 of the same figures. The piece and each escape
carry one drain's current. All six pass.

Measured again after the [follow-up](#follow-up), on 2026-12-07, by the same
extraction, the resistors of each drain's path to the pin of `out` solved with
the other drain open, and the same check. MB, the wire's last stop, now reaches
the via of MA, which keeps it; the placements are the same:

| PDK | Drain | A via each | Short piece | Long piece |
| -- | -- | -- | -- | -- |
| gf180mcuD | MA, keeping | 6.84 Ω | 6.88 Ω | 8.25 Ω |
| gf180mcuD | MB, reaching | 6.97 Ω | 6.83 Ω | 6.74 Ω |
| sky130A | MA, keeping | 37.27 Ω | 37.25 Ω | 37.22 Ω |
| sky130A | MB, reaching | 37.44 Ω | 37.06 Ω | 37.07 Ω |

MB's path, which the piece now joins, is 0.15 and 0.23 Ω shorter than with a via
of its own on gf180mcuD, and 0.38 and 0.37 Ω on sky130A: the kept via stands at
MA's drain, nearer the column, so MB's path along m2 is shorter by more than the
piece adds. As before, the placements differ in more than the piece, and MA's
path, which no piece joins, measures 6.84 to 8.25 Ω on gf180mcuD. The one via
carries 0.050 mA a cut on gf180mcuD, 0.28 of via1's 0.18 mA at 125 °C, and 0.050
mA a cut on sky130A, 0.46 of 0.108 mA, where the busier of two vias carries 0.22
and 0.43 of the same figures. All six pass sign-off, the electromigration check
among it. The drawn metal that the reach adds wasn't measured again.

### Not measured

- A reaching via in any construction but the turn above, and one kept at the
  lower join: the prototype kept the upper join's.
- A wire with a stop besides the two joins, which is what the rule takes: the
  scan's and the prototype's wire is of the two joins alone.
- A piece longer than 490 nm: up to 720 nm for two marked joins on gf180mcuD.
- A wire more than one metal above the escapes, whose two stacks and whose one
  reaching stack were never drawn here, and so whether two stacks draw at its
  figure.
- Windows wider than an escape, where an access's lane has more than one place
  across, which the lowering refuses of a native access today.
- One row's devices matched and the other's not, and so the 610 nm of the table.
- DRC of any reaching via; a gate's resistance and capacitance with a piece.
- Contacts, in any of the above, but what step 4 measured
  ([Two rows' drains on a piece](#two-rows-drains-on-a-piece)).

## The lowering

The lowering has to draw one stack of vias and continuous metal from it to both
straps, at every offset from where the two ranges part to what two vias need,
and a space past it for step 5, with the via kept over the upper join and over
the lower, the other strap on either side, matched and unmatched and mixed, on
both PDKs, with no notch and no shape under its layer's least area. Three
constructions could do it, and step 2 chooses among them by prototypes.

- **A turn.** The graph of the measurement above: a junction, the escape to it
  and a piece from it to the via. The graph doesn't change, and a script can
  write it with `junction` and `segment`. The proof has to take the escapes, the
  piece and the pad as one conductor, the fills have to close the pad's notch
  with the strap on either side and beside a matched pad, and least area has to
  count the joined metal. A rule that took every two shapes of one net that are
  joined through others as one conductor would let real notches through, so the
  rule has to be of this joint.
- **The turn's graph, drawn as one region.** The same graph, and the lowering
  draws one shape more, a region on the escapes' metal, whose edges are the
  reaching escape's outer edge and the far edge of the via's pad along the
  track, and the pad's edge on the reaching escape's side and the escape's end
  across it, and takes the joint's members and the region as one conductor,
  whose gaps the fills and the proof read as any one conductor's. What an access
  is doesn't change, and no rule of spacing is relaxed between shapes that the
  graph joins elsewhere.
- **A pad that reaches.** The shared via's pad on the escapes' metal is drawn
  out along the track until it covers the reaching join's escape, and that join
  is an access onto the via. No notch can form between a pad and a piece, as
  there is no piece, and the aligned case is the reach of no length. But an
  access is a straight escape from its pin to its landing in one fixed lane
  (passes/graph_rows.rs, `access_lane`), so the graph has to gain an access
  whose landing stands beside its pin, with where its escape ends, and the
  lane's proof has to take it. A script's `access(..., landing = ...)` is
  refused where the two windows don't overlap, and of a third access
  (procedural/landings.rs), so the script's word changes too. And the drawn-out
  pad faces native metal that an ordinary pad doesn't: it has to be checked
  against every obstacle under its whole footprint, and a notch against the
  reaching join's own strap metal is still the fills'.

The measurement is of the first alone. The second and third are judgements from
reading the failures: the third makes the aligned case and the reaching one a
single thing but changes what an access is in the graph, in the lowering and in
scripts; the second changes the least outside the drawing. This proposal would
prototype the second first.

## Steps

1. **The expansion's bound reads the matched enclosure.** `PdkLayers` reads
   `signoff.matched_cuts`, and facing.rs takes each via's own least pad: the
   matched one where that join's own contact is marked, the descriptor's least
   otherwise. Two pads stand half of each and the metal's space apart, centre to
   centre, so two marked joins on gf180mcuD need 730 nm and one marked and one
   not 610 nm. Each is a least figure, as the lowering may draw a larger pad and
   never a smaller. The bound holds of two pads that the proof keeps a space
   apart, which two rows' joins are where nothing joins them on the escapes'
   metal; where the expansion can't tell that, it keeps today's bound. So it
   refuses nothing that draws. Its gate is end to end, on fixtures of such
   separate pads, sampled as the scan was, and what it expects is written from
   the figures before the new expansion runs. On gf180mcuD the expansion refuses
   every sample from 520 to 720 nm with both joins marked and from 520 to 600 nm
   with the upper alone marked and with the lower alone, in the refusal's words
   and with those figures. On sky130A, and on either PDK with neither join
   marked, it refuses no sample that it doesn't refuse today. A
   `no_matched_enclosures` statement takes the mark from the devices that it
   names: where it leaves both joins unmarked the expansion refuses nothing new,
   and where it names one of two marked devices the result is that of one join
   marked alone. Each newly refused sample is shown to be one that the lowering
   refuses today, and each sample that draws today is asserted drawn; if a
   sample that the figures refuse draws today, the bound is wrong and the step
   stops there. A test holds the figure that `PdkLayers` reads equal to
   `Tech::matched_enclosure`'s for each metal and cut. This step stands without
   the others, and the rule of steps 3 and 4 is of the pairs that it refuses.

2. **The lowering draws a reaching via.** Prototypes of the constructions, the
   second first, and the one chosen built, with what the graph, the lane's proof
   and a script's words need. It applies to this joint alone, by a mark in the
   graph or by a pattern that no graph has today: turns of junctions and
   segments are drawn already, an unmarked one keeps its drawing, and every
   layout golden is unchanged by this step. Whichever construction is chosen,
   the step gives a script a way to write the exact graph that it qualifies, a
   mark among it if the construction has one.

   Its gate is graphs written by hand in the lowering's cases, each as step 3's
   expansion will emit it, with a column beside the two joins, the keeping
   join's access and what the reaching join gets among it: every offset on the
   grid from the first where the ranges part to what two vias need; the via kept
   over the upper join and over the lower; the other strap on each side of it;
   both joins marked, the keeping one alone, the reaching one alone, and
   neither; both PDKs. Each asserts one stack of vias, over the join that the
   rule keeps it at, the wire's run from its first stop to its last, continuous
   metal from the stack to both native terminals, the proof's clearance of
   everything else, and, where either terminal is marked, the descriptor's
   matched enclosure of the stack's first cut as drawn, on each of its metals
   that the descriptor gives one for. Cases with a `cuts` stated assert the cuts
   as drawn, how many and along which axis. One case has another net's escape
   that the piece blocks, which the lowering refuses, one has a neighbouring
   wire beside a kept via that the reaching join's mark widens, and one is a
   whole fixture reflected, which draws as its image.

   Short, long, reflected and marked placements then pass finish, DRC, LVS and
   the matched cuts' check on both PDKs, in a fixture block in
   framework_tests/private of a 2-finger device under a 4-finger one, written as
   a script. The same gate, run with windows wider than an escape, the keeping
   join's alone among them, lifts that condition of
   [the rule](#which-pairs-it-takes) if it passes; run for a wire more than one
   metal above the escapes, with that wire's own figure, it lifts the other for
   the pairs of escapes' and wire's layers that pass, and for no others. The
   construction and its reasons are recorded under "The lowering" of
   decisions/routing.md, and a change to a script's words under "Procedural
   layouts" there.

3. **A diagram's gate straps use it.** The expansion makes the reaching via for
   each pair of gate straps that [the rule takes](#which-pairs-it-takes), in
   place of the refusal, and records no such pair in `Expanded.apart`. Today's
   refusal and record then go for the pairs whose two joins still take a via
   each, after aligned and reaching sharing. No block's expansion golden or
   layout golden changes, which the step asserts. Its tests are the cases of
   [the rule](#which-join-keeps-the-via), each both taken and kept, lowered and
   not expanded alone: the latch's wire, with a column beside both joins, with
   the upper join the outer one and with the lower; a wire with a column on each
   side of the pair, whose upper join keeps the via; a wire to an edge that is
   that edge's pin, the reaching join nearer the edge, whose exported piece runs
   from the edge to the kept via; a pair with a contact of the wire's net
   between its two joins, which keeps today's rule; a wire of two gate joins
   alone, with `pin = True` and with a `width` statement of its net on its
   layer, refused as today; three joins with two of them aligned and with none,
   and two upper joins with one lower that reaches to the nearer, whose pair
   with the farther is neither refused nor recorded; several lower joins near
   one upper; a column between the joins and one in their brackets; no `cuts`,
   one stated, which the shared via takes and draws, two that agree and two that
   differ, the drawn cuts asserted, how many and along which axis; joins on two
   layers; a `mirror_x` that pairs two pairs, both taken, and one whose image
   isn't, where neither reaches; a `half_turn` about a pair's own middle, whose
   two joins are each other's images, where it doesn't reach; a `mirror_y` of
   four rows whose two wires' pairs are each other's images with their upper and
   lower joins exchanged, where both reach if each has its wire's first or last
   stop and none does otherwise; the grid points at each side of what two vias
   need, one stack under it and two from it on where two draw today; a pair with
   the reaching join alone marked, the descriptor's matched enclosure drawn on
   each metal that it gives one for; and the failure of a crossing escape in its
   words. The fixture of step 2 is written as a diagram. stick_format.md's
   "Wires and joins" says the rule as [What](#what) does, of gate straps and
   with what two vias need as the bound; step 4 adds the contacts to it and step
   5 the hand-off, and the routing decision "Two rows' contacts, or two rows'
   gate straps, that face each other on one wire share one via, ..." under
   "Stick diagrams" of decisions/routing.md is rewritten to it, with what was
   measured; an aligned via stays the upper one's.

4. **Contacts** that the [decision](#decided) doesn't except, as step 3 did gate
   straps, once the expansion can read the exception. Its tests add a pair with
   one contact of a matched group's device and one not, one whose device a
   `no_matched_enclosures` statement names, a pair on a net stated
   resistance-critical, pairs at each side of what two vias need, and another
   net's contact whose escape the piece blocks. What the piece does to a
   contact's resistance and to the current through the one via is qualified on
   the construction that step 2 chose, by extraction and the electromigration
   check of a fixture, before the rule is on. No block's golden changes.

5. **The hand-off a space past the figures** ([Decided](#decided), 1). It keeps
   the reaching pairs that steps 3 and 4 find under what two vias need, with
   their keeping joins and their images, and then finds more among the joins
   that still share no via, by the same conditions with `most` under what two
   vias need and the escapes' metal's space more: 960 nm for two marked joins on
   gf180mcuD, 540 nm on sky130A. Found in one pass with the wider figure, a join
   could have a second candidate within the margin, and a pair that reached
   would be refused again. Some of those draw today with a via each, and they
   are the only pairs of this proposal whose drawing moves. Review of this
   proposal found five things that taking such a pair changes, and the step says
   of each whether the pair is taken, with a test of the drawing before and
   after:

   - a wire of the two joins alone loses its run, and with it a `pin = True` and
     a `width` statement's only segment, which is why the rule above kept such a
     wire on today's rule until the [follow-up](#follow-up);
   - a pin at an edge is the piece to the wire's next stop, which is another
     stop once the nearer join reaches, so its exported rectangle changes;
   - a parent's via lands on an exported run. The rule for which join keeps the
     via keeps the run's first and last stops, but the exported rectangle is of
     the shapes as solved, and a stop that the lowering places, a column's, can
     shift when the clearances about it change. The test was to compare the
     exported rectangle and show that the parent's via still fits, which the
     user's decision of 2026-12-07 superseded ([Decided](#decided), 3);
   - the kept via becomes a matched device's on both metals where the reaching
     join alone is marked, wider on the wire's metal, beside a neighbouring wire
     that cleared the plain one;
   - a statement that names the reaching join by a label held that join's own
     via.

   Its gate is those five; step 3's two upper joins with one lower, the farther
   upper now within the margin, where the lower still reaches to the nearer;
   gf180mcuD's unmatched straps 520 nm apart on a wire that the rule takes, with
   a stop besides the two joins, which fail with two vias before the step and
   draw with one after it, while the scan's own wire of the two joins alone
   still fails; and every golden that changes listed in the change and shown to
   be one that the rule means. If a case can't be kept, the margin is narrowed
   for it or the pair keeps a via each.

   As built (#272): the first finding keeps a via each, by the rule above. The
   run keeps the reaching join's stop, a junction that its turn holds across in
   place of the first pass's order beyond the turn, which kept the next stop
   0.31 um past it on gf180mcuD and failed a column that the rows' end pressed
   against the pair. Its height is the lowering's, and moved with one stack: a
   pin at an edge 365 nm on sky130A, a whole run's export 430 nm on gf180mcuD
   and 250 nm on sky130A, and a column's pin that ends at the track 430 nm on
   gf180mcuD, in review. The second and third findings are taken all the same,
   as the user decided on 2026-12-07 ([Decided](#decided), 3): no test compares
   a pin with the layout before the step or lands a parent's via on it. Every
   pin form draws on one stack, and the tests hold each exported pin to the
   rectangle that the routing as solved gives it, its layer and all four
   coordinates: the wire's run as drawn, from an edge's boundary node to the
   first stop, between two columns' stations, or a column from its station to
   its edge. The fourth and fifth are taken with the marked join, or the named
   one, keeping its via, which is drawn as it was, and a pair whose mark and
   statement ask for both keeps a via each. A pair that a symmetry statement's
   images or a crossing escape undo keeps a via each, refused nothing. A sweep
   of the margin, 1,776 cases of the gate straps' fixture on both PDKs at every
   10 nm, drew every case on one stack (its coverage in the routing decision
   "Two rows' contacts, or two rows' gate straps, that face each other on one
   wire share one via, ..."). No golden changed. The [follow-up](#follow-up)
   replaced the keeping join by the mark, `cuts` and statements, the via each
   where they asked for both, and the via each of a wire of the two joins alone.

## Decided

By the user, on 2026-12-06, and the third on 2026-12-07.

1. **The hand-off stands the escapes' metal's space past what two vias need by
   the descriptor's figures,** the matched enclosure among them: up to 960 nm on
   gf180mcuD and 540 nm on sky130A for a wire on metal 2. The figures alone
   leave a few pairs failing: gf180mcuD's unmatched straps first drew 10 nm past
   theirs, on the strap's own metal, which no figure of the vias gives, and the
   like may hold beside a matched pad. The space covers that measured shortfall
   many times over. The cost is that pairs between the figures and the hand-off,
   which draw with two vias today, share one instead, and that a longer piece
   blocks more of the escapes' metal across the track. The other way to close
   the shortfall, the expansion reckoning the strap's metal as the lowering
   does, is a second derivation of the lowering's geometry.

   The proposal builds this last, as step 5, which is its own ordering and not
   part of what was decided. Steps 3 and 4 take the pairs under the figures,
   none of which draws today, so they move no layout; the margin's pairs are the
   ones that do, and review found five ways in which taking one changes a
   drawing that exists ([Steps](#steps), 5). Until step 5, a pair past the
   figures that the lowering can't draw fails as it does today, with its note.

2. **Gate straps first, then contacts; the contacts of a net stated
   resistance-critical keep today's rule.** For contacts: the facing rule treats
   contacts and gate straps alike, and a rule of gate straps alone is an
   exception to remember. Against those of a resistance-critical net: a
   contact's piece carries its row's current through metal as narrow as an
   escape, which the other row's contact doesn't, and whether that matters there
   is a design judgement that the tool shouldn't make unseen. One via also
   carries both rows' current, as an aligned shared via does today, which the
   electromigration check and the join's `cuts` hold.

   How the proposal reads this, which is its own and not part of what was
   decided: a pair of contacts is excepted where either of the two is a MOSFET's
   source or drain on a net stated resistance-critical
   ([intents.md](../../intents.md#resistance-critical-nets)), and also where
   either is of a device in a matched group, as [the open question](#open) is
   the same of both. It goes by those intents and not by `Contact.matched`,
   which follows the enclosure: a `no_matched_enclosures` statement clears it,
   and that statement says nothing of a piece in one row's leg.

3. **A pair in the margin draws on one via whatever its wire or its columns
   export, and their pins stand where the lowering puts the track,** which may
   differ from where two vias put it (2026-12-07). Review of step 5 found the
   track's height moved with one stack, and pins with it: at an edge, a whole
   run's and a column's that ends at the track. The user's reason: the rules are
   to stay as simple as they can, layouts that change are acceptable at this
   point, as are API breaks, and what matters is that drawing blocks gets no
   harder and that layouts don't fail for reasons that the author can't foresee.
   A rule that kept a via each on a wire that exports a pin, built in review,
   was undone by it.

## Follow-up

By the user, on 2026-12-07, after a study by prototype of simpler rules, by the
same aims as [Decided](#decided), 3: the simplest rules that fail nothing that
draws, no harder blocks, and no failures for reasons that the author can't
foresee. Built as the follow-up of step 5.

1. **One construction in both passes.** Every pair that the rule takes keeps the
   reaching join's stop on the run, a junction that a distance of 0 holds at its
   turn, so the run spans at least what the wire lists whichever join keeps the
   via. Step 3's order beyond the turn went.
2. **The wire's stops alone choose the keeping join.** The join that is the
   wire's first or last stop reaches the other's via; where both are, or
   neither, the lower one reaches the upper one's. No mark, `cuts` or statement
   chooses: the shared via takes the `cuts` that either join states, a
   `no_end_pads` that names either join names it, and the via takes the matched
   enclosure where either is marked. So there are no conflicts, and no via each
   for them. The rule keeps the via inside the run, which the uncontacted NAND
   needed: with the NMOS straps keeping, its two wires' vias stood at their
   runs' ends, 600 nm apart, and the rows 655 nm farther apart than with the
   contact kept; with the PMOS straps keeping, the cell is 5.215 by 6.070 um
   against 5.215 by 6.725 um, 0.395 um under the contacted NAND's 6.465 um.
3. **No condition that the wire keep a run, and short runs fixed in the
   expansion.** A wire of the two joins alone has a run, from the kept via to
   the reaching join's stop. Where that stop is the wire's first or last, a tail
   ends the run past it, away from the kept via, by a segment that the lowering
   draws a grid step long at least and as long as the run's least area or its
   pin's least length needs. Without it, gf180mcuD's wires of the two joins
   alone failed in the lowering at short offsets, unmarked from 10 to 180 nm and
   pinned with a strap marked from 10 to 90 nm; with it they draw.

Measured by sweeps of both passes every 10 nm, on both PDKs, by every marking,
either join on the right, nine forms of a wire of gate straps and five of
drains: every one of 15,316 placements drew on one stack, where today's rules
drew 11,272 of them, none lost. Rejected, each with what it failed: the upper
join always keeping (a `mirror_y` of four rows whose pairs drew was refused, as
the statement maps one channel's upper join to the other's lower one, and so
"the marked join, else the upper"); step 5's rule for both passes, a conflict
refused (56 placements of conflicting marks, `cuts` and statements that drew
were refused); the wire's end keeping, step 3's rule for both passes (it fails
nothing, and leaves the NAND 0.655 um taller); the marked join first (it fails
nothing, and nothing needs it: the unmarked strap keeping drew in every
one-marked case, step 5's shortfalls at 610 to 640 nm among them); a wire of the
two joins alone keeping no junction, its one stop the kept via (it refused the
`pin = True` and failed the `width` of 852 cases that drew with a via each); and
a one-sided `Distance` in the IR, a lowering change, where a directed segment
says the same (decisions/routing.md, "Two rows' contacts, or two rows' gate
straps, that face each other on one wire share one via, ...").

## Open

- **An excepted contact on a piece.** Whether a piece of escape-wide metal in
  one row's leg, as long as the two joins stand apart, matters to a matched
  group or a resistance-critical net is an analog designer's question, which
  this proposal doesn't answer. Until it is answered those contacts keep today's
  rule.
- **A matched device's gate on a piece.** At gf180mcuD's least width of metal 1,
  230 nm, the piece adds about two squares to the reaching device's gate at 490
  nm, about three at 720 nm and, with step 5, about four at 960 nm, before the
  pad; a gate's own polysilicon is far more, but neither was measured. The two
  devices of a mirrored pair get the same piece. A matched pair whose two
  devices stand one above the other would get it on one of them alone. The
  proposal takes gate straps of matched devices as it takes others; whether any
  matched group should be kept from it is the same designer's question.
- **Which construction the lowering takes** ([The lowering](#the-lowering)):
  decided by the user on 2026-12-06 from step 2's prototypes: the turn's graph
  drawn as one region, sized as prototyped and owned by the turn. Step 2 builds
  it, with the reasons and the rejected constructions in the routing decision "A
  joint of two rows' joins on one via is drawn as one region, ...".
- **Wider windows and taller stacks.** For a window wider than an escape the
  expansion can reckon a range, but the lowering refuses a native access whose
  window, shrunk by its escape's end pad, leaves more than one place across
  (passes/graph_rows.rs, `access_lane`). Qualifying a wider window needs the
  lowering to choose that place, for the keeping join's access and the reach
  alike. A wire several metals up has pads between its cuts that two stacks keep
  apart ([Where each form holds](#where-each-form-holds)). Step 2 qualifies each
  or leaves it on today's rule.
- **The pairs that the rule doesn't take**
  ([Which pairs it takes](#which-pairs-it-takes)): several candidates, another
  stop of the wire between the two joins, a column in brackets, `cuts` that
  differ, and pairs whose images don't reach the same way. Each keeps the band
  until a later change gives it a rule.

## To watch

A strap joins things in one line, and this proposal adds one more local
connection that the lowering finds for the author. If downstream blocks go on
reporting an obvious local connection that can't be drawn, in shapes other than
this one, the language may lack a word for local interconnect in general. One
case doesn't show that.

## Rejected

- **Reaching only where the expansion refuses today, by today's bound.** Matched
  straps 520 to 720 nm apart on gf180mcuD would still fail, between an offset
  that draws with one via and an offset that draws with two. Step 1 moves the
  bound first.
- **The margin in the first build.** It is the one part that moves layouts that
  draw, and three rounds of review each found another thing that it changes of
  one ([Steps](#steps), 5).
- **Two vias first, and a reaching via where the lowering fails on them.** It
  needs no figure and moves no layout that draws, but a drawing would then
  depend on a failed solve, a second lowering costs its time where the first
  already failed slowly, and a failure may have another cause than the pair.
- **A keyword on the wire or the join.** See
  [Why the diagram doesn't write the piece](#why-the-diagram-doesnt-write-the-piece).
- **The lowering choosing between one via and two.** It takes a graph and places
  it; a choice between two graphs is a kind of choice that it doesn't have, for
  the sake of pairs that a figure of the descriptor can part.
- **One via for every two rows' joins, however far apart.** A long piece under
  the track blocks the escapes' metal across it and moves layouts that draw, the
  folded cascode's among them.
- **The via at the upper join always,** as an aligned one is. Where the lower
  join is the wire's last stop, the run would end short of it, and the wire's
  pin would be shorter than its text lists.
