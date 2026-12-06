<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: two rows' joins on one wire share a via at any offset

Status: proposed on 2026-12-06, and its two choices [decided](#decided) by the
user on that day. Nothing is built. The figures are of main `11413a0ae`, from
probes run by hand through the lowering's end-to-end fixtures
([What was measured](#what-was-measured)).

A wire that takes a gate strap of the row above and one of the row below,
`wire("a", a_pin, gate(pmos, "a"), gate(nmos, "a"))`, draws where the two straps
stand one above the other, and where they stand far apart. Between the two it
fails: the straps are too far off for one via and too near for two
([stick_format.md](../stick_format.md#wires-and-joins)). How far apart they
stand is nothing that the diagram writes. It follows from the devices' fingers
and sizes and from the PDK.

This proposal draws that wire at every offset, for the pairs that it
[takes](#which-pairs-it-takes). Where two vias don't fit, the two joins share
one via, the upper one's, and the lower join reaches it by a short piece of its
escape's metal along the track. A diagram's text doesn't change, and no word is
added.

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
([stick_format.md](../stick_format.md#what-a-stick-diagram-does-not-say)). Here
the author has to learn a rule of the vias to write the topology.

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

      one via               one via, the upper's,        as today
      as today              and a piece along the
                            track on the escapes'
                            metal
```

### Where each form holds

The expansion judges a pair by its two windows, as it does today
(expansion/facing.rs). Each join's via can stand anywhere in its window shrunk
by half an escape at each side. From those two ranges it has two figures:
whether the ranges meet, and the farthest apart that the two points can stand,
`most`.

- **Aligned,** where the two ranges meet: one via stands on both, as today.
  Nothing of this proposal changes it.
- **A via each,** where `most` is at least the hand-off: as today.
- **Reaching,** in every other case: one via, the upper join's, and the lower
  join's escape joined to it along the track. How long the piece is, is the
  lowering's, within the two windows.

So there are two hand-offs. The one from aligned to reaching is exact and is the
expansion's own. The one from reaching to a via each needs no precision, because
a reaching via draws on both sides of the place where two vias first fit. It
stands on purpose past that place:

- **What two stacks need** is the largest, over every metal from the escapes' up
  to the one below the wire's, of two figures of the descriptor: the cut's size
  and space, and the pad on that metal and the metal's space. On the escapes'
  own metal the pad is a matched device's where the descriptor gives a matched
  enclosure of that cut, whether the two devices are matched or not.
- **The hand-off** is that and the escapes' metal's space more
  ([Decided](#decided), 1).

| Wire | What two stacks need | Hand-off |
| -- | -- | -- |
| gf180mcuD, metal 1 to metal 2 | 260 + 2 × 120 + 230 = 730 nm | 960 nm |
| sky130A, metal 1 to metal 2 | 150 + 2 × 55 + 140 = 400 nm | 540 nm |
| sky130A, metal 1 to metal 5 | via4's cuts, the largest: 800 + 800 = 1600 nm | 1740 nm |

Only the first two rows were measured, and only what two vias do there
([Not measured](#not-measured)). If a stack through several metals doesn't
qualify in step 2, the rule takes wires one metal above the escapes alone, and
the others keep today's rule.

### Which pairs it takes

A pair reaches where all of these hold. Any other keeps what it has today: the
refusal where two vias can't stand, and a via each elsewhere.

- **One upper join and one lower join of one kind,** on one layer, the upper
  escaping down and the lower up, with no column of the wire written between
  them: what facing asks today.
- **Neither is aligned with another join.** Joins that share a via today go on
  sharing it, and they are found first. A pair one of whose joins shares a via
  with a third keeps today's rule.
- **Neither has another candidate.** No third join of either row stands under
  the hand-off from either of the two. Several lower joins near one upper, or
  the reverse, keep today's rule.
- **No column stands in brackets with either join.** A column in brackets stands
  at or between its brackets' vias, so making two vias one would move it.
- **Their `cuts` agree.** A shared via takes one `cuts`, and two joins that
  state different ones of one via are refused at both today
  (expansion/written.rs). A pair whose two joins state different `cuts` keeps
  today's rule.
- **No symmetry statement maps the one row onto the other.** The via stands at
  the upper join, so its image under such a statement would stand at the lower
  one.

For the symmetry statements each of the two joins is the shared via, one point,
as two aligned joins are today. The turn of the lower escape is a node that the
expansion pairs with its image where the two stand at mirror places, as it pairs
any other.

Two things still fail for a pair that the rule takes. Another net's escape that
must cross the track between the two straps meets the piece, as it would meet a
`strap` there; the failure names the piece and says what to write: order the
tracks so that the other net's track is on its own row's side, or give each row
a track. And stated `cuts` or a wide wire can make two vias too large beyond the
hand-off, which fails in the lowering with the note that it has today.

### Why the diagram doesn't write the piece

- **The author has nothing to add.** At each offset there is one sensible
  drawing, and the offset isn't in the text. A word for the piece would be
  written on one PDK and not the other, and at some points of a sweep.
- **The choice that is the author's is already theirs.** One track or two is
  written as the diagram's rows, and stays so.
- **The three forms are the PDK's via rules, not the language's.** The language
  says that a wire joins what it lists on its track. The
  [routing decision](../internal/decisions/routing.md) "Two rows' contacts, or
  two rows' gate straps, that face each other on one wire share one via, ..."
  rejected a word for the aligned case on the same ground: facing joins share a
  via already.

### What it removes, and what stays

For a pair that the rule takes, the author no longer meets the band's refusal or
the lowering's failure past it: the aligned via is the reaching one of no
length, and the hand-off is generous, so the expansion needs no figure of the
pads that the lowering draws.

The code that covers the difference between the expansion's figures and the
lowering's stays, because other pairs still need it:

- **The band's refusal** (`Facing::TooNear`) stays for the pairs that the rule
  doesn't take, the contacts that the [decision](#decided) excepts among them.
- **The record and the mark** behind the note that explains a lowering's failure
  in the expansion's words (`Expanded.apart`, `Lack.unseparated`, and their
  readers in failure_words.rs and diagram.py) stay for every pair that still
  takes a via each. The expansion stops recording a pair that reaches.

The record and the mark can go only once nothing reads them: every excepted kind
of pair taken or given other words, and the failures beyond the hand-off
explained another way. That is a change of its own, not a step of this proposal.
So the proposal adds a form and removes none; what it removes is the band, for
most of the pairs that meet it.

## What was measured

### Where two vias draw

The table under [Why](#why) is a scan of `gates_offset.stk`
(ledare/layout/draw/lowering_cases) on both PDKs, with both rows' devices
matched and with neither, the upper spacer at 500 nm and the lower one stepped
so that the two straps stand 0 to 1000 nm apart in steps of 10 nm, to one side
alone, each case expanded and lowered by the production path. Its windows are
one escape wide, so each via has one place across. No case had one row matched
and the other not.

- **Both rows matched, gf180mcuD:** the first sampled draw is at 730 nm, which
  is the descriptor's figure. Its via1 is 260 nm, a matched device's metal 1
  encloses it by 120 nm (`signoff.matched_cuts`), and metal 1's space is 230 nm:
  260 + 2 × 120 + 230 = 730 nm. The expansion's bound today is 520 nm, from the
  cuts' size and space, so straps 520 to 720 nm apart reach the lowering and
  fail there.
- **Neither matched, gf180mcuD:** the first sampled draw is at 530 nm. The cuts'
  size and space ask 520 nm, and at 520 nm the lowering's first reported failure
  is not of the two vias: the upper join's via pad and the lower row's own strap
  metal face each other across a gap that nothing fills. No figure of the vias
  gives that.
- **sky130A,** both ways: the first sampled draw is at 400 nm, which is the
  expansion's bound. Its matched figure is of the contact below metal 1, not of
  the via above it.

### A turn, as the graph can already say it

The routing graph has junctions and segments left and right, so a turn and a
piece need nothing new in it. A throwaway change to the expansion made them for
each pair that it refuses, in place of the refusal, with no access for the lower
join. Fourteen placements got a turn: five on gf180mcuD and two on sky130A, each
with both rows matched and with neither. A placement is the two spacers'
lengths, and the two straps stand half their difference apart.

| Placement | Result | What the lowering said first |
| -- | -- | -- |
| gf180mcuD, 490 nm, the upper spacer 1480 nm and the lower 500 nm, neither matched | Drawn | An L on metal 1 under one via |
| gf180mcuD, 490 nm, the upper spacer 500 nm and the lower 1480 nm, neither matched | Refused | The via's pad and a fill at the piece face each other 190 nm apart, and nothing fills the gap |
| gf180mcuD, 490 nm, both matched, the spacers either way | Refused | The lower escape and the via's pad lack a proven separation |
| gf180mcuD, 250 and 450 nm; sky130A, 90 and 250 nm; gf180mcuD, 90 nm, both matched | Refused | The two escapes lack a proven separation |
| gf180mcuD, 90 nm, neither matched | Refused | Contradiction: the piece's run can't meet metal 1's least area |

One of the fourteen drew, and it was not run through DRC. Three things stand
behind the refusals:

- **Nothing makes the two escapes one conductor.** The proof takes two shapes as
  one where they are one object's, where they meet at one node of the graph, or
  by one of its rules of native metal (passes/proofs.rs, `one_conductor`). The
  two escapes meet different nodes and fall under none, so it holds them a space
  apart, though the piece covers all that lies between them.
- **The pad is taller than the piece.** A via's pad, of two cuts, reaches above
  and below the piece, and the lower escape faces it across a notch. The
  lowering's fills closed that notch in one of the two placements at 490 nm and
  not in the other.
- **Least area is of the piece's straight run and its end pads,** without the
  escape that leaves it at a right angle.

The two placements at 490 nm are the two spacers' lengths swapped, which puts
the lower strap on the other side of the upper. That is a difference by
direction as observed; a fixture reflected as a whole was not run.

### Which layouts move

The expansion records each pair of two rows' joins that takes a via each, of
those that it judges (`Expanded.apart`), with the farthest apart that their two
vias can stand. Of the 47 expansion goldens of this repository's blocks, one
holds any: the folded cascode on gf180mcuD, 18 records, all of `vdd` contacts,
the least of those figures 3745 nm. So none of the recorded pairs is under any
hand-off above. The record leaves out a pair one of whose vias a third join
shares, so it is no census of every pair, and steps 3 and 4 hold the goldens
that change to be the ones meant. The expansion's own fixtures hold nearer
pairs, which change with the rule.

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

### Not measured

- A reaching via in any construction but the turn above.
- A piece longer than 490 nm: up to 960 nm for gf180mcuD's wire on metal 2.
- A wire more than one metal above the escapes, whose two stacks and whose one
  reaching stack were never drawn here.
- Windows wider than an escape, where the lowering chooses each via's place.
- One row's devices matched and the other's not.
- DRC of any reaching via; a gate's resistance and capacitance with a piece.
- Contacts, in any of the above.
- Whether the expansion can read which nets are stated resistance-critical.

## The lowering

The lowering has to draw one stack of vias and continuous metal from it to both
straps, at every offset from where the two ranges part to the hand-off, with the
lower strap on either side, matched and unmatched and mixed, on both PDKs, with
no notch and no shape under its layer's least area. Three constructions could do
it, and step 2 chooses among them by prototypes.

- **A turn.** The graph of the measurement above: a junction, the escape to it
  and a piece from it to the via. The graph doesn't change, and a script can
  write it with `junction` and `segment`. The proof has to take the escapes, the
  piece and the pad as one conductor, the fills have to close the pad's notch
  with the strap on either side and beside a matched pad, and least area has to
  count the joined metal. A rule that took every two shapes of one net that are
  joined through others as one conductor would let real notches through, so the
  rule has to be of this joint.
- **The turn's graph, drawn as one region.** The same graph, and the lowering
  draws the joint, the pad on the escapes' metal, the piece and the escapes'
  ends, as one bounded piece of metal that covers them. What an access is
  doesn't change, and no rule of spacing is relaxed between shapes that the
  graph joins elsewhere.
- **A pad that reaches.** The shared via's pad on the escapes' metal is drawn
  out along the track until it covers the lower join's escape, and the lower
  join is an access onto that via. No notch can form between a pad and a piece,
  as there is no piece, and the aligned case is the reach of no length. But an
  access is a straight escape from its pin to its landing in one fixed lane
  (passes/graph_rows.rs, `access_lane`), so the graph has to gain an access
  whose landing stands beside its pin, with where its escape ends, and the
  lane's proof has to take it. A script's `access(..., landing = ...)` is
  refused where the two windows don't overlap, and of a third access
  (procedural/landings.rs), so the script's word changes too. And the drawn-out
  pad faces native metal that an ordinary pad doesn't: it has to be checked
  against every obstacle under its whole footprint, and a notch against the
  lower strap's own metal is still the fills'.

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
   never a smaller, so the bound refuses nothing that draws. Its gate is end to
   end, on both PDKs: every sampled offset that it newly refuses is one that the
   lowering refuses today, and every one that draws today still draws; with both
   joins marked, with the upper alone and the lower alone, with neither, and
   with a device that `no_matched_enclosures` names. A test holds the figure
   that `PdkLayers` reads equal to `Tech::matched_enclosure`'s for each cut.
   This step stands without the others.
2. **The lowering draws a reaching via.** Prototypes of the constructions, the
   second first, and the one chosen built, with what the graph, the lane's proof
   and a script's words need if it is the third. Its gate is graphs written by
   hand in the lowering's cases: every offset on the grid from the first where
   the ranges part to the hand-off, and the grid points at and each side of both
   hand-offs; the lower strap on each side; both joins marked, one, and neither;
   windows an escape wide and wider; a wire one metal above the escapes and one
   on the top metal; both PDKs. Each asserts one stack of vias, continuous metal
   from it to both native terminals, and the proof's clearance of everything
   else. One case has another net's escape that the piece blocks, which the
   lowering refuses, and one is a whole fixture reflected, which draws as its
   image. Short, long, reflected and matched placements then pass finish, DRC
   and LVS on both PDKs, in a fixture block in framework_tests/private of a
   2-finger device under a 4-finger one: written as a script here if a script
   can write the chosen graph, and otherwise as a diagram before step 3 turns
   the rule on. No diagram's layout moves in this step. The construction and its
   reasons are recorded under "The lowering" of decisions/routing.md, and a
   change to a script's words under "Procedural layouts" there.
3. **A diagram's gate straps use it.** The expansion makes the reaching via for
   each pair of gate straps that [the rule takes](#which-pairs-it-takes), in
   place of the refusal or of two vias, and records no such pair in
   `Expanded.apart`. Every other pair does what it does today. Its tests are the
   cases of that list, each both taken and kept: three joins with two of them
   aligned and with none, several lower joins near one upper, a column between
   the joins and one in their brackets, `cuts` that agree and that differ, joins
   on two layers, a `mirror_x` that pairs the two halves, and a statement that
   maps one row onto the other; and the failure of a crossing escape in its
   words. The fixture of step 2 is written as a diagram. stick_format.md's
   "Wires and joins" says the rule as [What](#what) does, and the routing
   decision "Two rows' contacts, or two rows' gate straps, that face each other
   on one wire share one via, ..." under "Stick diagrams" of
   decisions/routing.md is rewritten to it, with what was measured. The goldens
   that change are listed in the change and are the ones that the rule means.
4. **Contacts** that the [decision](#decided) doesn't except, as step 3 did gate
   straps, once the expansion can read the exception. Its tests add a pair with
   one excepted contact and one not, one whose device a `no_matched_enclosures`
   statement names, pairs at each side of both hand-offs, and another net's
   contact whose escape the piece blocks. What the piece does to a contact's
   resistance and to the current through the one via is qualified on the
   construction that step 2 chose, by extraction and the electromigration check
   of a fixture, before the rule is on.

## Decided

By the user, on 2026-12-06.

1. **The hand-off stands the escapes' metal's space past what two stacks need by
   the descriptor's figures,** the matched enclosure among them, for matched and
   unmatched pairs alike ([Where each form holds](#where-each-form-holds)): 960
   nm on gf180mcuD and 540 nm on sky130A for a wire on metal 2. The figures
   alone are not a safe hand-off: gf180mcuD's unmatched straps first drew 10 nm
   past theirs, on the strap's own metal, which no figure of the vias gives, and
   the like may hold beside a matched pad. The space covers that measured
   shortfall many times over. The cost is that pairs between the place where two
   vias first fit and the hand-off, which draw with two vias today, share one
   instead, and that a longer piece blocks more of the escapes' metal across the
   track. None of this repository's recorded pairs is so near
   ([Which layouts move](#which-layouts-move)). The other way to close the
   shortfall, the expansion reckoning the strap's metal as the lowering does, is
   a second derivation of the lowering's geometry.
2. **Gate straps first, then contacts; the contacts of a net stated
   resistance-critical keep today's rule.** For contacts: the facing rule treats
   contacts and gate straps alike, and a rule of gate straps alone is an
   exception to remember. Against those of a resistance-critical net: a
   contact's piece carries its row's current through metal as narrow as an
   escape, which the other row's contact doesn't, and whether that matters there
   is a design judgement that the tool shouldn't make unseen. One via also
   carries both rows' current, as an aligned shared via does today, which the
   electromigration check and the join's `cuts` hold.

How the proposal reads decision 2, which is its own and not part of what was
decided: a pair of contacts is excepted where either of the two is a MOSFET's
source or drain on a net stated resistance-critical
([intents.md](../intents.md#resistance-critical-nets)), and also where either is
of a device in a matched group, as [the open question](#open) is the same of
both. It goes by those intents and not by `Contact.matched`, which follows the
enclosure: a `no_matched_enclosures` statement clears it, and that statement
says nothing of a piece in one row's leg.

## Open

- **An excepted contact on a piece.** Whether a piece of escape-wide metal in
  one row's leg, up to the hand-off long, matters to a matched group or a
  resistance-critical net is an analog designer's question, which this proposal
  doesn't answer. Until it is answered those contacts keep today's rule.
- **A matched device's gate on a piece.** At the escape's least width the piece
  adds about two squares of metal 1 to the lower device's gate at 490 nm and
  about four at 960 nm, before the pad; a gate's own polysilicon is far more,
  but neither was measured. The two devices of a mirrored pair get the same
  piece. A matched pair whose two devices stand one above the other would get it
  on one of them alone. The proposal takes gate straps of matched devices as it
  takes others; whether any matched group should be kept from it is the same
  designer's question.
- **Which construction the lowering takes** ([The lowering](#the-lowering)),
  which step 2's prototypes decide.
- **The pairs that the rule doesn't take**
  ([Which pairs it takes](#which-pairs-it-takes)): several candidates, a column
  in brackets, `cuts` that differ, rows that a statement maps onto each other.
  Each keeps the band until a later change gives it a rule.

## To watch

A strap joins things in one line, and this proposal adds one more local
connection that the lowering finds for the author. If downstream blocks go on
reporting an obvious local connection that can't be drawn, in shapes other than
this one, the language may lack a word for local interconnect in general. One
case doesn't show that.

## Rejected

- **The reaching via only where the expansion refuses today.** It changes no
  layout that draws, but matched straps 520 to 720 nm apart on gf180mcuD would
  still fail, between an offset that draws with one via and an offset that draws
  with two.
- **A keyword on the wire or the join.** See
  [Why the diagram doesn't write the piece](#why-the-diagram-doesnt-write-the-piece).
- **The lowering choosing between one via and two.** It takes a graph and places
  it; a choice between two graphs is a kind of choice that it doesn't have, for
  the sake of pairs that a figure of the descriptor can part.
- **One via for every two rows' joins, however far apart.** A long piece under
  the track blocks the escapes' metal across it and moves layouts that draw, the
  folded cascode's among them.
- **A hand-off at exactly what two vias need.** See [Decided](#decided), 1.
