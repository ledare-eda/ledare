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
stand exactly one above the other, and where they stand far apart. Between the
two it fails: the straps are too far off for one via and too near for two
([stick_format.md](../stick_format.md#wires-and-joins)). How far apart they
stand is nothing that the diagram writes. It follows from the devices' fingers
and sizes and from the PDK.

This proposal draws that wire at every offset. Where two vias don't fit, the two
joins share one via, the upper one's, and the lower join reaches it by a short
piece of its escape's metal along the track. A diagram's text doesn't change,
and no word is added.

## Why

A downstream ADC's latch has a 2-finger NMOS under a 4-finger PMOS. The wire of
each output takes both rows' gates, and gf180mcuD places the two straps 0.49 um
apart. The expansion refuses the wire and says to give each row's gates a track
of its own, joined by the net's column. The inverter wrote that form before
facing gate straps shared a via, and it made gf180mcuD's cells 0.295 um taller.

What the same text does today, by how far apart the two straps stand across,
measured on `gates_offset.stk` in steps of 10 nm:

| PDK, devices | Refused by the expansion | Refused by the lowering | Draws, two vias |
| -- | -- | -- | -- |
| gf180mcuD, unmatched | 10 to 510 nm | 520 nm | from 530 nm |
| gf180mcuD, matched | 10 to 510 nm | 520 to 720 nm | from 730 nm |
| sky130A, either | 10 to 390 nm | none | from 400 nm |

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
offset.** The same holds of two rows' contacts, but for those of a matched
device's metal ([Decided](#decided), 2).

```
        offset 0           under the hand-off        beyond the hand-off

  upper   ▒▒                 upper       ▒▒           upper         ▒▒
          │                              │                          │
  m2  ════●════              m2  ════════●════        m2  ════●═════●════
          │                         ┌────┘                    │
  lower   ▒▒                 lower  ▒▒                lower   ▒▒

      one via               one via, the upper's,        a via each
                            and a piece along the
                            track on the escapes'
                            metal
```

- **One rule.** Today's shared via is the case where the piece has no length.
  The facing rule becomes: the lower join lands on the upper join's via, by its
  escape and a piece along the track. It is not a third case beside "shared" and
  "apart".
- **The hand-off.** Under a distance that the PDK's figures give, the two joins
  share one via. From it on, each takes its own, as today. A shared via needs
  the straps aligned and two vias need room, but a shared via with a piece draws
  at any offset, on both sides of the place where two vias first fit. So the
  hand-off needs no precision: it stands on purpose past that place, and the
  expansion needs a figure that is safely enough, not the pads that the lowering
  will draw ([Decided](#decided), 1).
- **What still fails.** Another net's escape that must cross the track between
  the two straps meets the piece, as it would meet a `strap` there. The failure
  names the piece and says what to write: order the tracks so that the other
  net's track is on its own row's side, or give each row a track. Stated `cuts`
  or a wide wire can make two vias too large beyond the hand-off, which fails in
  the lowering as today ([What it removes](#what-it-removes)).

After this the table above reads "draws" in every cell.

### Why the diagram doesn't write the piece

- **The author has nothing to add.** At each offset there is one sensible
  drawing, and the offset isn't in the text. A word for the piece would be
  written on one PDK and not the other, and at some points of a sweep.
- **The choice that is the author's is already theirs.** One track or two is
  written as the diagram's rows, and stays so.
- **The three outcomes are the PDK's via rules, not the language's.** The
  language says that a wire joins what it lists on its track. The routing
  decision rejected a word for the aligned case on the same ground: facing joins
  share a via already.

### What it removes

The proposal is held to leaving fewer rules than it found. Today the expansion
judges a pair before any geometry is solved, by figures that only bound what the
lowering draws, and three things exist to cover the difference:

- **The band's refusal** (`Facing::TooNear`, and its paragraphs in
  stick_format.md and the routing decision). It goes for every kind of join that
  shares a via at an offset.
- **The gap** between the expansion's bound and the lowering's, which the
  generous hand-off closes without the expansion learning the lowering's pads.
- **The note** that explains the lowering's failure in the expansion's words
  (`Expanded.apart`, `Lack.unseparated`, and their readers in failure_words.rs
  and diagram.py). Beyond the hand-off it serves only a pair whose vias a stated
  `cuts` or a wide wire makes too large. Step 3 finds, on the fixtures that hold
  the note today, whether any failure is left that the lowering's own words
  don't explain, and removes the record and the mark if none is.

Every kind of join that keeps today's rule keeps all three, and by
[the decision on contacts](#decided) the contacts of a matched device's metal
do, until [the open question](#open) of them is answered.

## What was measured

### Where two vias draw

The table under [Why](#why) is a scan of `gates_offset.stk`
(ledare/layout/draw/lowering_cases) on both PDKs, matched and unmatched, the
upper spacer at 500 nm and the lower one stepped so that the straps stand 0 to
1000 nm apart in steps of 10 nm, each case expanded and lowered by the
production path.

- **The matched boundary is the descriptor's.** gf180mcuD's via1 is 260 nm, a
  matched device's metal 1 encloses it by 120 nm (`signoff.matched_cuts`), and
  metal 1's space is 230 nm: 260 + 2 × 120 + 230 = 730 nm, where the lowering
  first draws. The expansion's bound today is 520 nm, from the least pad, so
  matched straps 520 to 720 nm apart reach the lowering and fail there.
- **The unmatched boundary is 10 nm past the descriptor's.** At 520 nm the two
  cuts fit, and the lowering fails on something else: the upper join's via pad
  faces the lower row's own strap metal across a gap under metal 1's space that
  nothing fills. No figure of the vias gives that.
- **sky130A has no such gap,** matched or not: its matched figure is of the
  contact below metal 1, not of the via above it.

### A turn, as the graph can already say it

The routing graph has junctions and segments left and right, so a turn and a
piece need nothing new in it, and a script can write them today. A throwaway
change to the expansion made them for each pair that it refuses, in place of the
refusal, with no access for the lower join:

| Placement | Result | What the lowering said |
| -- | -- | -- |
| gf180mcuD, 490 nm, unmatched, lower strap left of the upper | Drawn | An L on metal 1 under one via |
| The same, lower strap right of the upper | Refused | The via's pad and a fill at the piece face each other 190 nm apart, and nothing fills the gap |
| gf180mcuD, 490 nm, matched, either way round | Refused | The lower escape and the via's pad lack a proven separation |
| 250 to 450 nm, both PDKs | Refused | The two escapes lack a proven separation |
| gf180mcuD, 90 nm, unmatched | Refused | Contradiction: the piece's run can't meet metal 1's least area |

One placement of fourteen drew, and it was not run through DRC. Three things
stand behind the refusals:

- **One conductor ends at a node.** The proof takes two shapes as one conductor
  where they meet at one node of the graph. The two escapes meet different
  nodes, so it holds them a space apart, though the piece covers all that lies
  between them.
- **The pad is taller than the piece.** A via's pad, of two cuts, reaches above
  and below the piece, and the lower escape faces it across a notch. The
  lowering's fills close that notch one way round and not the other.
- **Least area is of the piece's run alone,** where the L as a whole has plenty.

That a script's graph draws one way round and is refused in its mirror image is
a fault of its own, whatever this proposal does.

### Which layouts move

The expansion records every pair of two rows' joins that takes a via each
(`Expanded.apart`). Of the 47 expansion goldens of this repository's blocks, one
holds any: the folded cascode on gf180mcuD, 18 pairs of `vdd` contacts, the
nearest 3745 nm apart. No block's pair stands near either boundary, so no
block's layout moves at any hand-off under 3.7 um. The expansion's own fixtures
hold pairs from 200 nm up on their test PDK, and those under the hand-off change
with it.

### What the expansion can read

- **Whether a strap is a matched device's:** `Contact.matched` of the placed
  rows (rows/placed.proto), which the expansion already reads.
- **The matched enclosure:** the descriptor's `signoff.matched_cuts`, which the
  expansion's `PdkLayers` can read as it reads the cuts' size and space. The
  lowering reads the same figure through `Tech::matched_enclosure`.

### Not measured

- A piece longer than 490 nm, which a hand-off past the boundary needs: up to
  about 960 nm on gf180mcuD with the proposed margin.
- DRC of any shared via with a piece.
- Contacts, in any of the above.
- Whether a block's `no_matched_enclosures` statement reaches `Contact.matched`.

## The lowering

The lowering has to draw one via and the lower join's metal to it, at every
offset from 0 to the hand-off on the grid, either way round, matched and
unmatched, on both PDKs, with no notch and no shape under its layer's least
area. There are two ways to say it, and step 2 chooses between them by a
prototype.

- **A turn.** The graph of the measurement above: a junction, the escape to it
  and a piece from it to the via. The graph doesn't change. The proof has to
  take two shapes as one conductor where a shape that joins both covers what
  lies between them, the fills have to close the pad's notch both ways round and
  beside a matched pad, and least area has to be the joined conductor's. Those
  are three changes to the proof and its fills, and the offsets fall into
  regimes that behave unlike each other: the escape under the pad, beside it
  across a notch, and clear of it.
- **A pad that reaches.** The shared via's pad on the escapes' metal is drawn
  out along the track until it covers the lower join's escape: one rectangle,
  which the lower escape enters from below and the upper from above. No notch
  can form, at any offset or either way round, and the aligned case is the reach
  of no length, which is today's shared via. The graph has to say that an access
  lands on a via that doesn't stand over its pin, which it refuses today, and a
  script's `access(..., landing = ...)` gets the same meaning
  ([procedural_layouts.md](../procedural_layouts.md#the-routing)). Not
  prototyped.

The second looks like the smaller and the more regular change, and it is the one
that this proposal would try first. That is a judgement from reading the
failures, not a measurement.

## Steps

1. **The expansion's bound reads the matched enclosure.** `PdkLayers` reads
   `signoff.matched_cuts`, and `facing.rs` takes the matched pad where either
   join's strap is a matched device's. gf180mcuD's matched straps 520 to 720 nm
   apart are then refused by the expansion, at both joins, with the figures and
   the remedy, where today the lowering fails on them. It refuses nothing that
   draws: a matched pad is never narrower than the figure. This step stands
   without the others, and what it reads is what the hand-off needs; step 3
   removes its refusal again for the joins that share a via at an offset. A test
   holds the expansion's figure equal to the lowering's on both PDKs.
2. **The lowering draws a shared via whose joins are offset.** The prototype of
   the pad that reaches, then the turn if it fails, and the one chosen built.
   Its test is the scan above with the graph written by hand: every offset to
   the hand-off on the grid, both ways round, matched and unmatched, both PDKs,
   each drawn. A fixture block in framework_tests/private, a 2-finger device
   under a 4-finger one, passes DRC and LVS on both PDKs with it, written as a
   script, so that no format changes in this step. No diagram's layout moves.
3. **A diagram's gate straps use it.** The expansion makes the shared via for
   each pair under the hand-off, in place of the refusal, with the names of its
   new parts, their places for the symmetry statements, and the join's `cuts`
   naming the shared via as today. The failure of a crossing escape gets its
   words. stick_format.md's "Wires and joins" says the rule as [What](#what)
   does, and the routing decision "Two rows' contacts, or two rows' gate straps,
   that face each other on one wire share one via, ..." is rewritten, the band
   and its refusal leaving it. The fixture of step 2 is written as a diagram.
   The step counts what it removed against [What it removes](#what-it-removes).
4. **Contacts** whose metal isn't a matched device's, as step 3 did gate straps,
   with a fixture that shows how often the piece blocks another net's escape.
   Those of a matched device's metal keep today's rule ([Decided](#decided), 2).

## Decided

By the user, on 2026-12-06.

1. **The hand-off stands the layer's space past what two vias need by the
   descriptor's figures,** the matched enclosure among them: 730 + 230 = 960 nm
   on gf180mcuD, for matched and unmatched alike. At 730 nm itself, gf180mcuD's
   unmatched straps 520 nm apart would still fail in the lowering, on the
   strap's own metal; the space covers that measured shortfall of 10 nm many
   times over. The cost is that pairs between the boundary and the hand-off,
   which draw with two vias today, share one instead, and that a longer piece
   blocks more of the escapes' metal across the track. No block of this
   repository has a pair under 3.7 um. The other way to close the sliver, the
   expansion reckoning the strap's metal as the lowering does, is a second
   derivation of the lowering's geometry.
2. **Gate straps first, then the contacts whose metal isn't a matched device's;
   the contacts of a matched device's metal keep today's rule.** The placed rows
   mark that metal (`Contact.matched`): a matched group's devices have it, and
   so do the devices that carry a net stated resistance-critical
   ([layout.md](../layout.md#g13-wider-lines-and-end-pads)). For contacts: the
   facing rule treats contacts and gate straps alike, and a rule of gate straps
   alone is an exception to remember. Against those of a matched device's metal:
   a contact's piece carries its row's current through metal as narrow as an
   escape, which the other row's contact doesn't, and whether that matters there
   is a design judgement that the tool shouldn't make unseen. One via also
   carries both rows' current, as an aligned shared via does today, which the
   electromigration check and the join's `cuts` hold. The price is that the
   refusal, the gap and the note stay for those contacts
   ([What it removes](#what-it-removes)).

## Open

- **A matched device's contacts on a piece.** Whether half a micron of
  escape-wide metal in one row's leg matters to a matched group or a
  resistance-critical net is an analog designer's question, which this proposal
  doesn't answer. Until it is answered they keep today's rule.
- **A matched device's gate on a piece.** The piece adds about two squares of
  metal 1 to the lower device's gate, well under a gate's own polysilicon, and
  the two devices of a mirrored pair get the same piece. A matched pair whose
  two devices stand one above the other would get it on one of them alone. The
  proposal shares the via there as anywhere; whether any matched group should be
  kept from it is the same designer's question.
- **Which construction the lowering takes** ([The lowering](#the-lowering)),
  which step 2's prototype decides.

## To watch

A strap joins things in one line, and this proposal adds one more local
connection that the lowering finds for the author. If downstream blocks go on
reporting an obvious local connection that can't be drawn, in shapes other than
this one, the language may lack a word for local interconnect in general. One
case doesn't show that.

## Rejected

- **The shared via only where the expansion refuses today.** It changes no
  layout that draws, but matched straps 520 to 720 nm apart would still fail,
  between an offset that draws with one via and an offset that draws with two.
- **A keyword on the wire or the join.** See [What](#what).
- **The lowering choosing between one via and two.** It takes a graph and places
  it; a choice between two graphs is a kind of choice that it doesn't have, for
  the sake of pairs that a figure of the descriptor can part.
- **One via for every two rows' joins, however far apart.** A long piece under
  the track blocks metal 1 across it and moves layouts that draw, the folded
  cascode's among them.
