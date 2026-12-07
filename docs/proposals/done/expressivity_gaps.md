<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: closing the open Stick expressivity gaps

Status: built, every step on main. Decided by the user on 2026-11-23
([The user's decisions](#the-users-decisions)), and built in its six steps: the
limits where their writers meet them; rows of capacitor units and a script's
word for them (commit 289632ad2, commit 41121506a); the capacitor array drawn by
its script, which replaced its Python layout (commit 8931a6743), the user
accepting the sign-off figures that it moved (decision 12); the RC low-pass
drawn from its diagram; and Stick's cases (commit 09c21acda). Written that day
from a review of the ports' table of what a stick diagram can't say, read at
46367cda3, and from the user's answers to the review's questions. Probes were
run for it at 121a1036f ([the appendix](#appendix-the-probes)). It was revised
three times before the decisions, after its review, a re-check and the Stick
thread's finding of R66's cause: the row's bound holds the clearance, the leg's
length is the PDK's, the array's single cuts name their vias, the tie reaches
`vss` by its rail continued, and the host's check of a stub's order says what
the order must hold.

## Why

The ports of the blocks to stick diagrams kept a table of what a diagram
couldn't say, 64 rows, in a thread's private notes. The review read every row
against main:

| State | Count |
| -- | -: |
| Fixed on main | 25 |
| Not a gap | 6 |
| Moot or superseded | 3 |
| Open | 30 |

Of the 30 open rows, no block fails for any. A procedural layout
([procedural_layouts.md](../../procedural_layouts.md)) can say 13 of them today,
and the rest are small costs that the blocks' READMEs give, with one exception:
**no row holds an array of capacitor units, and no tap row stands among passive
rows alone, so neither a diagram nor a script can draw the capacitor array**
(R41, R62). Python's direct drawing draws it, and the RC low-pass, the last two
blocks that use it.

The table is where no agent of the repository reads it. This proposal ends it:
each open row is closed by a step here, is a limit written where its writer
meets it, or is a fix that waits for a named trigger, recorded in a file
([Every open row](#every-open-row)). It is not a list to keep: a new gap is
written at its place in the guide, with its trigger if it has one.

## The user's decisions

Of 2026-11-23, on the review's questions:

1. **The open rows move into the repository, but not into
   [framework_feedback.md](../framework_feedback.md),** which the user is
   working to retire. They go into a proposal of their own that is finished in
   the immediate future: this one.
2. **A free end's length stays the lowering's,** with no new statement now (R1,
   R22, R23).
3. **Passive leaves are a real gap, and are closed now,** with a stacked CDAC to
   prove the feature. Scripts only for now, as an array seems hard to express in
   a diagram; the user isn't certain of that.
4. **Picking one of a cell's several pins is a script's for now** (R3, R46,
   R57).
5. **The DAC comparator's two pins per supply are fixed when it gets its first
   parent,** after the probe, which was run for this proposal
   ([The DAC comparator's rail pins](#the-dac-comparators-rail-pins-r60)).

Of 2026-11-23, on this proposal's questions, each as it recommended but the
ninth:

06. **"Stacked CDAC" means today's grid,** drawn by a script as stacked rows of
    capacitor units ([The proof](#the-proof-a-stacked-cdac)).
07. **The script replaces `cdac_layout.py` if it holds the four conditions,**
    the DAC comparator's whole sign-off among them, and is a `framework_tests`
    specimen if it doesn't. No variant in `blocks/cdac`.
08. **The RC low-pass is ported to a stick diagram,** step 5. `Layout`'s direct
    drawing then has no block user. Whether direct drawing itself goes is a
    later question: Ledare's fixtures use it.
09. **A unit row takes `turned` now.** The proposal recommended that it wait for
    a block with units that aren't square ([Turned units](#turned-units)).
10. **Each limit is written where its writer meets it,** and never in a list of
    its own ([The documentation step](#the-documentation-step)).
11. **A diagram may state a tie among passive rows alone too.** The rows' rule
    is lifted for both front ends, and the fixture `mim.stk` loses its dummy
    NMOS ([What the rows gain](#what-the-rows-gain)).
12. **The script replaces the Python with the sign-off figures that it moved,**
    accepted by the user on 2026-11-23 ("Accept, replace Python"), after
    decision 7's conditions were held: the spec passes on both PDKs, sky130A's
    gain at 0.9714 against its 0.97, and each figure that moved further from
    today's is within a rule that already fell short, compactness, same wiring
    and same coupling, or outside its check's scope, CO.6iii
    ([The proof](#the-proof-a-stacked-cdac)).

## Every open row

R-numbers are the review's, the table's rows in their order. R65 and R66 were
found on 2026-11-23, after the review. "Script" says whether a script says it
today.

| Row | What a diagram can't say | Script | Disposition | Where it is written |
| -- | -- | -- | -- | -- |
| R1 | A crossing's runs' and free ends' lengths | an upper bound, `most_gap` | Accepted (decision 2). Reopens with R23 | [stick_format.md, Free ends](../../stick_format.md#free-ends); a decision entry, step 1 |
| R3 | One of a subcell's two pins of a net | yes | A script's (decision 4) | [Halves](../../stick_format.md#halves); a sentence and a decision entry, step 1 |
| R6 | Two tracks held in y about a channel's centre | likely | Accepted, with R54 | The mirror bank's README, "The layout drawn"; a decision entry, step 1 |
| R16 | A column rising from a contact on the track's own layer | yes | Limit | [Each variant checks](../../stick_format.md#each-variant-checks); the script's word, step 1 |
| R17 | A run on a rail's own line, over the rail | yes | Limit, one block's cost | The OTA's README, "ota_low_offset" |
| R18 | One pin for two rows' straps that land on a rail at one x | not applicable | Limit, one block's cost | The double tail's README, "The stick diagram" |
| R20 | Two names for two wires of a net on one track from one column | yes | Limit, one block's cost | The `why` at the double tail's diagram's labelled vias |
| R22 | A four-track crossing's ends without a `mirror_x` per end track | not applicable | The idiom | [Free ends](../../stick_format.md#free-ends) |
| R23 | A free end placed against a clearance | an upper bound | Waits: a block whose symmetry check fails on an unplaced end | [Free ends](../../stick_format.md#free-ends); the decision entry of R1 names the trigger |
| R28 | One contact of a row with no axis | yes | Limit | [Halves](../../stick_format.md#halves); the power switch's README |
| R30 | Two landing stacks on one terminal | likely | Limit | [decisions/blocks.md](../../internal/decisions/blocks.md), the voltage divider's port; a sentence in [Wires and joins](../../stick_format.md#wires-and-joins), step 1 |
| R33 | More than one via where a join lands on a terminal | likely | Waits: a terminal whose one via fails electromigration | The resistor preamp's README, "Electromigration", step 1 |
| R38 | `over` on a gate strap | yes | Limit | [Columns](../../stick_format.md#columns) |
| R39 | A single cut at one of a row's own contacts, apart from its net's vias. A routing via's is named already, by `cuts = "one"` on its join | no: a script's `at` names routing vias alone | Closed without a statement: the user decided on 2026-12-06 that the redundant cuts accept a row's cut whose size sets it at one, which the cell records (decisions/signoff.md, "The redundant cuts hold every connection to two cuts ...") | [Stating a choice](../../stick_format.md#stating-a-choice) and [procedural_layouts.md, Statements](../../procedural_layouts.md#statements), step 1: it has no text since framework_feedback.md was trimmed |
| R41 | Passive leaves: the capacitor array and the RC low-pass | the RC low-pass | **Closed here:** steps 2 to 5 | — |
| R45 | A track order that follows the children's sizes | likely | Waits: a second parent whose order follows its children's sizes | The buffer's README and [Rows of cells](../../stick_format.md#rows-of-cells), step 1 |
| R46 | One of a child's several pins on a port | yes | A script's (decision 4). A diagram's form waits for the first diagram parent that needs one pin of several | [Rows of cells](../../stick_format.md#rows-of-cells); the decision entry of R3 |
| R47 | A track over a child's gates, within its extent | not probed | Limit: a parent reads its children's pins alone | A sentence in [Rows of cells](../../stick_format.md#rows-of-cells), step 1 |
| R50 | A track that lands on a child's edge pin on a filled layer and runs on over the cell | no | Limit of the lowering's | [Rows of cells](../../stick_format.md#rows-of-cells), with its workaround |
| R53 | Two tracks of a layer unordered where they don't overlap in x | yes | Limit | [What the order binds](../../stick_format.md#what-the-order-binds); the script's word, step 1 |
| R54 | A half turn of two rows' contacts that escape the same way | likely | Accepted, with R6 | The OTA's README; [decisions/blocks.md](../../internal/decisions/blocks.md); the decision entry of R6 |
| R55 | Two columns on one pin, ordered both ways by a strap's brackets | yes | Limit, if step 1's probe still finds it | A sentence in [Straps](../../stick_format.md#straps), step 1 |
| R56 | A run or column that ends at a port alone | yes | Limit | [Edges and pins](../../stick_format.md#edges-and-pins) |
| R57 | `pass_through` of some of a port's pins | yes | A script's (decision 4) | [Rows of cells](../../stick_format.md#rows-of-cells); the decision entry of R3 |
| R58 | A track beside a row of cells, within its height | no | Waits: a parent that needs a wire in a seam or beside a short cell. The lowering's | [Rows of cells](../../stick_format.md#rows-of-cells); [lowering.md](../../lowering.md#lowering-boundary-and-limits), step 1 |
| R59 | A strap of columns alone | yes | Limit | [Each variant checks](../../stick_format.md#each-variant-checks) |
| R60 | One pin for a rail that is continued on both sides of a cell | likely | Waits: the DAC comparator's first parent (decision 5). Probed | The DAC comparator's README and [Rows of cells](../../stick_format.md#rows-of-cells), step 1 |
| R61 | A stepped join, a via at one height and the next higher | yes | Limit | A sentence in [Wires and joins](../../stick_format.md#wires-and-joins), step 1 |
| R62 | A tap rail among passive rows alone | no | **Closed here:** step 2, for a diagram and a script alike (decision 11) | — |
| R63 | An upright rail pin under the child's own m3 | no | Limit, if step 1's probe finds it | A sentence in [Rows of cells](../../stick_format.md#rows-of-cells), step 1 |
| R65 | A script's subcell that carries a column of a net that it otherwise doesn't touch | no; a diagram's can | Limit of scripts. Waits: a script whose subcell must carry another cut's net | [procedural_layouts.md, Subcells](../../procedural_layouts.md#subcells); a sentence, step 1 |
| R66 | Not a diagram's: the lowering lands a via on a MIM capacitor's bottom plate where the plate is the via's own terminal | no client gives it such a terminal | **A defect, the Stick thread's.** DRC refuses the drawing on gf180mcuD. Its cause is wider: the deck holds the plate's space against the plate's own net's metal, and the lowering holds it from other nets alone, so it wouldn't catch a leg that is too short either. Latent: no row gives a bottom plate as a terminal, and the unit row's leg has its length by rule | The Stick thread has taken it, on branch `t3/lowering-mim-plate-landing`. Until its fix merges, a line in [lowering.md](../../lowering.md#lowering-boundary-and-limits), step 1; whichever of the two merges second leaves the line out |
| R67 | A placer joining a row of subcells' pins by tracks | yes, through a channel of its own | **Not a gap:** the idiom. A subcell's solve sizes its gaps for its own routing alone, by design, so a placer's tracks don't fit within the row's height on its pins; the placer lands on each pin from an open layer, rises out of the row and runs its tracks in its own channel beside it | [procedural_layouts.md, Subcells](../../procedural_layouts.md#subcells), "A placer joins its subcells' pins through a channel of its own"; a diagram's alike, [Rows of cells](../../stick_format.md#rows-of-cells) |
| R68 | Not a diagram's: a script can't list its circuit's devices or read which net each one's terminals are on, so it restates a naming rule of its schematic's | no; `matched_nets` reads a net's image where the schematic declares one, and the placed rows' pins carry their nets after `place_rows` | Limit, as a diagram names its devices too. Waits: a second script that restates a schematic's naming rule | [procedural_layouts.md, What it reads](../../procedural_layouts.md#what-it-reads) |
| R69 | Not a diagram's alone: a least width of the cell, or a least distance between two things | no; `most_gap` bounds a distance from above alone | Limit. The capacitor array widens `vss`'s column (`vss_width`) to hold its cell at the SAR ADC's column's width, which the Python layout reached by its margins. Waits: a second block that must reach a width | [procedural_layouts.md, the routing's words](../../procedural_layouts.md#the-routing); the array's README, "Layout" |

**R65** follows from a rule that the user accepted for scripts: a script's cut
is read from its declarations, not its metal, as the placer's metal exists only
once the subcell's cell does. A net that no device, instance or rail of the
subcell has crosses no cut, so its export is refused. A diagram's cut is read
from the metal, so its subcell passes a strap through. The guide states the
rule, and not this consequence. Until a script needs it, the placer runs the
column itself, over the subcell on a layer that its blocks leave open, as the
folded cascode's cut specimen runs its m4 straps, or on a net that the subcell
has, as the fixture that found it does. The fix would be a declaration that the
plan reads before the rows are placed, which makes the net a port of the cut and
its export required. No script that is planned needs it: the capacitor array
below has no subcell, and the SAR ADC's top level places blocks.

**R66** was found by this proposal's first probe. A request whose pin is a
capacitor unit's bottom plate, with a stub down from it on the plate's metal,
draws: the lowering takes the stub and the plate as one conductor, and stands
the via where the wire is shortest, against the plate or on it. On sky130A the
pad reaches 0.2 µm past the plate's side, and the PDK's deck and Ledare's own
find nothing. On gf180mcuD the via stands on the plate, and DRC finds 24
violations of MIMTM.1, MIMTM.2 and MIMTM.5. So it is a defect and no limit: the
lowering draws what DRC refuses and says nothing.

Its cause, as the Stick thread found it, is wider than a pin on a plate.
**gf180mcuD's deck holds the bottom plate's space, 1.2 µm, against Metal4 of the
plate's own polygon too** (MIMTM.1). It takes as the plate the Metal4 that
touches FuseTop, within FuseTop grown by 1.06 µm, and measures every Metal4 edge
outside that. Today's lowering holds the space from other nets alone, and takes
a plate with the stub and the pad that join it as one conductor. So it draws a
pad of the plate's net nearer the plate than the space, and wouldn't catch a leg
that is too short ([the row's rule](#what-the-rows-gain)). The Stick thread's
probe of this proposal's first leg, 1.5 µm with the via at its foot, the pad
0.965 µm from the plate, found MIMTM.1 20 times. The CDAC's Python is clean
because it keeps its vias the plate's space and half a track from the plates.

The fix is the Stick thread's, which has taken it (option A, branch
`t3/lowering-mim-plate-landing`): the lowering holds the space against the
plate's own net on gf180mcuD, from a new field of the descriptor, and holds
MIMTM.5 through the GDS layer that the two share. After it, the lowering steers
a pad clear of its plate, or refuses a leg too short for that, where today it
draws. Of the three rules: MIMTM.1 is the cause above; MIMTM.5, the top plate's
space to a via on the bottom plate, the proof never checks, as it never pairs a
via4 with the top plate's layer; MIMTM.2, the plate's overlap of a via on it,
isn't modelled, and the fix leaves no routed via where it applies. Step 1 writes
the defect in lowering.md only if it merges before the fix, and the fix then
removes the line.

**R67** and **R68** were found on 2026-11-23 by the five-bit current DAC's
specimen of a script's array of subcells, `//framework_tests:current_dac_bits`.

**R67** first looked like a gap. The block ran its tracks of the outputs and the
ground across its row of slices on m4, within the row's height, landing on each
slice's m3 pins there. Each slice's solve had sized its gaps for its own
routing, so the pins left room for one via, not three tracks, and the block's
solve refused them. A slice could keep the room by a stated gap from `rules()`,
which on sky130A has to stay under the 6 um latch-up distance to its tap row. A
diagram's subcell is solved alone too, and could state such a gap only as a
number of its own, as a diagram's formulas don't read the PDK's rules. That a
subcell's solve sees only its own drawing is by design (the user, 2026-11-23).
The block instead joins the slices' pins through a channel of its own: it lands
on each pin by a via up to m4, which the slices leave open, within the slice,
rises on m4 out of the row, and joins each net's risers by a track on m3 in the
channel above the slices, whose gap its own solve sizes. A pin takes the landing
where the via's whole pad fits on it, across and along: on sky130A the slices
draw the pins that the block lands on 330 nm wide, as a via3's pad on m3 is 320
nm across, which m3's least width, 300 nm, can't hold, however long. It needs no
stated gap, and its cell is 19 % smaller on gf180mcuD and 23 % on sky130A than
the stated gaps drew it. A column on the pin's own layer that goes on from it
out of the row isn't the idiom, as it leaves the row only where the pin reaches
the row's edge, which a subcell shorter than the tallest doesn't. Had the
channel not served, a slice would have taken the room that its placer needs as
an argument, `subcell(bit, i, tracks = 3)`, a gap stated from its placer's need
rather than a number that the slice guesses, which reads better than a fixed
gap.

**R68** is narrower than "no circuit": before its rows are placed, a script
reads `p()`, `value_in`, `pdk()`, `rules()` and `matched_nets`, which gives a
net's image where the schematic declares the symmetry (`matched_nets("inp").b`),
and after, the placed rows' pins with their nets. What it can't do is list the
circuit's devices, or read which net each device's terminals are on. A row's
pattern names devices before it is placed, so the specimen's script states the
schematic's rule for the bits' devices and nets again, `a b c e ...`, skipping
the dummy LSB's `d`. A diagram names its devices as literally. A word that read
the module's devices and their terminals' nets, as a schematic's
`child(field).ports` reads a child's ports, would let a script derive them; one
script restating one rule doesn't need it yet.

The 34 rows that are fixed, no gap or moot need nothing: the review gives each
one's merge request and the guide's lines that state it. Of the fixed rows it
found four leftovers, which [the documentation step](#the-documentation-step)
takes.

## Capacitor units in rows

The main step. It closes R41's array and R62.

### What is there today

- **A row of capacitors holds one capacitor,** its multipliers' top plates on
  one bottom plate
  ([layout.md, Rows of resistors and of a capacitor](../../layout.md#rows-of-resistors-and-of-a-capacitor)).
  An array puts each unit on a bottom plate of its own, among other capacitors'
  units, which only Python's `Layout.capacitor_unit` draws
  ([decisions/layout_library.md](../../internal/decisions/layout_library.md#resistors-capacitors-and-diodes),
  "Capacitor arrays place their units one at a time.").
- **A tap row needs a transistor row or a row of cells in its frame.** The rows'
  checks refuse a frame where no row has transistors, lifted beside rows of
  cells alone ([decisions/rows.md](../../internal/decisions/rows.md#rows), "Taps
  are rows."). A capacitor ties no substrate, and a cell without a tap has a
  floating substrate in its extracted netlist: the array's DNL was 0.08 to 0.10
  LSB so, where it is 0.005 with its tap.
- **`exclude_fill` in a script or a diagram names rows of cells alone.** On
  gf180mcuD each unit's bottom plate carries its own NDMY, and `Layout.finish`
  refuses two that stand under 20 µm apart, unmerged (DE.4). The array's Python
  states one area over all its capacitors.
- **The array's layout,** `blocks/cdac/cdac_layout.py`, is 187 lines of
  coordinates: the grid of units, a channel of tracks below each row, the bottom
  plates' wires down to their tracks, shields, the columns and a tap in the
  corner. `cdac_placement.py` deals the units to the grid.

### What the probes showed

Two probes of the lowering, on both PDKs. Neither places a row: the units are
`Layout.capacitor_unit`'s, and the pins and the row's bound are handed to the
lowering as a row's placement would give them
([the appendix](#appendix-the-probes)).

- **The bottom plate itself is no terminal to route from.** With the plates as
  the pins and a stub down from each on the plate's metal, the lowering draws,
  and stands each via against the plate or on it. DRC refuses that drawing on
  gf180mcuD (R66).
- **From a short leg, under the row's bound, it draws a clean channel.** Four
  units of two capacitors, `C1 C2 C1 C2`, each with a leg drawn first; the pins
  are the legs' feet and the top plates' pads; the row's bound, legs included,
  carries the bottom plate's space on the plate's layer, as a row of a
  capacitor's does; and one order stands a shield, the two nets' tracks and a
  second shield below the bound. On both PDKs it draws, and DRC finds nothing:
  - each stub runs straight down from its foot, centred under its unit, to a via
    of two cuts on its net's track, C2's stubs passing under C1's track;
  - the pads of the plates' metal stand the plate's space or more below the
    bound, to their nearest edge: 1.2 µm on sky130A, where the bound's space
    binds, and 1.515 µm on gf180mcuD, where the tracks' pitch on m5 binds first;
  - the upper shield stands in the strip that the pads keep clear, 0.625 and
    0.46 µm below the bound, as it has no pad of the plates' metal there;
  - a stub at its layer's least width, 300 nm on a leg of 320 on sky130A, and
    one at the leg's width both pass DRC.
- **On gf180mcuD the leg's length decides it.** With one track and no shield
  above it, the first pads stand the plate's space below the feet exactly, and
  DRC then turns on the leg: MIMTM.1 four times with a leg of 0.28, 0.42 or 0.44
  µm, and nothing with one of 0.46 or 0.48 µm. That is the deck's figure: its
  plate reaches 1.06 µm from the top plate, 0.46 µm past the drawn plate's edge
  along the leg, and a pad must stand 1.2 µm from there. The run above was clean
  with a leg of 0.42 µm only because the shield took the first place and the
  pads stood lower. On sky130A every length tried is clean.

So the row draws a leg of a length that the PDK gives, the bound then holds the
clearance, and the probes show nothing that the lowering lacks for one channel.
They don't show a placed row, the lower side of a channel, the columns' stacks
or an array's size. **Step 2's first test is the second probe on a placed row**:
the same graph on a row of `capacitor_units` that the rows' placement placed,
its pins and bound the placement's own, with DRC on both PDKs, before anything
else of step 2 builds on it. It includes the tight case on gf180mcuD, the
shortest leg that the row allows with the first pad at the bound's space.

### What a script writes

A sketch, for two bits. The words' exact form is step 2's and step 3's.

```python
def layout():
    """C0, C1's two units and the dummy's, in two rows over a substrate tie."""
    upper = capacitor_units("upper", "C1 CD", legs = "down")
    lower = capacitor_units("lower", "C0 C1", legs = "down")
    exclude_fill("upper", "lower", why = "the units' own exclusions, merged")
    place_rows(
        [upper, lower, rail("tie", "vss")],
        gaps = [exact_gap("upper", "lower", _CHANNEL)],
    )
    for row in ("upper", "lower"):
        _top_wire(contacts(row, "top"))  # the row's top plates, on their pads
        tracks = [_track(net, contacts(row, net)) for net in _nets_of(row)]
        above(bound(row), *tracks)       # every pad below the row's bound
```

A script computes which unit goes where, as `cdac_placement.py` does, and writes
each row's pattern from it. Its rows, its tracks and its channels' height follow
from `p().bits` and `rules()`.

### What the rows gain

- **A row of capacitor units,**
  `capacitor_units(name, pattern, legs = "down" | "up", turned = [])`. Its
  pattern names a capacitor of the schematic at each place, and `-` at an empty
  one. Each name draws one unit of that capacitor, as `capacitor_unit` draws it:
  a top plate on a bottom plate of its own, with the PDK's markers. A capacitor
  may be named many times in a row, and in several rows.
- **Units stand at one pitch,** a bottom plate's space apart, and an empty place
  keeps its pitch. The row is centred on the axis by its places, so rows of as
  many places stand column over column. The pitch is the units' extent across as
  drawn, turned or not, and the plate's space; a row's units are of one extent
  as drawn, across and along, or the placement refuses the row, naming two that
  differ.
- **`turned` turns a row's units** ([Turned units](#turned-units)).
- **Each unit has a leg.** The row draws it on the bottom plate's metal, from
  the plate's edge on the `legs` side, centred under the unit, as wide as a
  via's pad of one cut is across. It gives the routing a terminal that isn't the
  plate, at one place across.
- **The leg's length is the PDK's.** It reaches at least as far from the top
  plate as the PDK's deck takes the bottom plate to reach: 1.06 µm on gf180mcuD,
  which is 0.46 µm past the drawn plate's edge. The figure is the descriptor's,
  `plate_reach_nm` of the capacitor's layout (`CapacitorLayout`, pdk.proto),
  1060 on gf180mcuD and unset on sky130A, where the leg is as long as it is
  wide. The lowering's proof reads the same field. The rows' placement refuses a
  unit row whose leg would be shorter. So the foot stands where the deck's plate
  ends, or beyond.
- **Its contacts are each unit's two terminals:** `a`, the pad over the top
  plate, on the metal above the bottom plate, and `b`, the leg's foot, a window
  as wide as the leg. They are named `<row>.<capacitor>.<a or b>.<k>`, k
  counting the capacitor's units in the row from the left, as a cell's several
  pins of a port are counted. `contacts(row, net)` gives a net's terminals in
  the row, left to right.
- **Its bound holds the clearance, against the plate's own net too.** The rule:
  a pad of the plate's metal, with its whole enclosure, stands at least the
  capacitor's space from the bottom plate as the deck takes it, whatever its
  net. The row's bound, `row.<name>`, is the box of its conductors and cuts, the
  legs among them, and carries that space on the plate's layer, as a row of a
  capacitor's does. An order against it keeps every shape of what it orders that
  space from the bound, pads too, to their nearest edge, and it reads no net:
  the probe's pads of a unit's own net stand 1.2 µm below their own feet. The
  bound ends at the feet, the feet stand where the deck's plate ends or beyond,
  and the host accepts a stub only under such an order (below). So the pad
  stands the space from the deck's plate. On the side without legs the deck's
  plate is the drawn plate, which the bound encloses. A stub from a foot crosses
  the bound's edge as the foot's own conductor, at the leg's width or less, with
  no pad there.
- **The row's envelope includes its legs.** The gap to the next row, the
  channel, is measured from the feet.
- **A tap row may stand among passive rows alone,** as a substrate tie: a tap
  row on a ground port that no transistor has as its bulk, which
  `checking::substrate_tie` already tells. The refusal of a frame where no row
  has transistors stays for a frame of tap rows alone. The tie is centred on the
  axis and spans the passive rows, as a tie beside rows of cells spans them; a
  rail's `width` is its height, and nothing narrows a tie. The Stick thread
  confirms that lifting the rule changes nothing in the lowering.
- **The tie is a diagram's too** (decision 11). The rows' check is one, which
  both front ends reach, and nothing is added to Stick's front end. A diagram's
  rail on a ground port among passive rows alone is drawn as a tie, as the power
  switch's `vss_tie` is among its rows. Ledare's diagram fixture
  `ledare/tests/stick_block_test/mim.stk`, which ties its substrate by the tap
  of a dummy NMOS because of this gap, loses the dummy and is step 2's test of a
  diagram's tie; its golden moves. stick_format.md's Rails says it. The user's
  "scripts only for now" is of the unit rows.

**What holds a pad off its own plate.** The lowering proves no space between a
pad and a plate of its own net that a stub joins: they are one conductor. So the
order against the bound is what holds it, and a script states its orders. Two
checks make a miss a refusal and not a DRC finding:

- `via(..., at = <a unit's foot>)` is refused at its call: a pad on the foot
  stands within the plate's space, as the first probe's leg of 1.5 µm showed,
  whose pad on gf180mcuD reached 0.965 µm from the plate.

- After the run, each stub that leaves a foot must end at a via that one order
  holds off its row's bound, pad and all. The host accepts the stub only where
  one order:

  - names the row's bound and the via, or the bound and a segment that the via
    stands on, that order not `own`, as `own` orders a segment's body and leaves
    its pads out;
  - puts the via on the legs' side of the bound: below it for legs down, above
    it for legs up;
  - covers the bottom plate's layer: it states no `layers`, or names that layer
    among them.

  It refuses any other, at the stub's call, saying which of the three fails: no
  order, a reversed one, one that `layers` keeps to other metal, and an `own`
  one of the track. Two orders that reach the via through a third thing don't
  count: a shield between them has no metal on the plate's layer, and holds
  nothing there.

Both are the host's, in step 3, each case with a test. Step 2's first test draws
the misses too, on its placed row: a track that no order holds, one ordered
above a legs-down row's bound, and one whose order names the tracks' metal
alone. It records what the lowering makes of each, a refusal or a pad inside the
space, which is what the host's checks must catch before it.

**The channels between rows are gaps as any.** A script's tracks stand between
two unit rows, and the lowering widens an `auto` gap to the room that they need
([layout.md, Gaps between rows](../../layout.md#gaps-between-rows)). An array
pins its channels at one height, which the script computes from `rules()`: from
the upper row's feet down, the plate's space to the first pad, the row's tracks
at their pitch, and the plate's space again from the last pad to the lower row's
plates, a shield in each of the two strips. There are two reasons to pin them.
The rows of a matched array stand at one pitch. And a matched group whose
members stand in several rows in unequal shares, across a gap that the lowering
derives, is to be refused, as the gap could move their centroids apart
([decisions/routing.md](../../internal/decisions/routing.md#stick-diagrams), "A
group in several rows across a derived gap is declared symmetric top to
bottom."). The host's guard reads rows of transistors alone today
(`ledare/layout/procedural/centroids.rs`), so it would pass an array unread.
Step 3 gives it each unit row's places, a capacitor's count in the row. The
dummy LSB's one unit then makes the array's shares unequal whatever holds the
gaps alike, and a pinned gap moves nothing. A channel pinned too low fails in
the lowering's words, which give the room that it needs.

**What is checked, and where:**

1. **At `capacitor_units`' call:** each name is a capacitor of the schematic or
   `-`, `legs` is a side, and `turned` names capacitors of the pattern, each
   once, at a turn of 90, 180 or 270.
2. **At `exclude_fill`'s call:** each name is a row declared before it, a row of
   cells or a passive row. The sketch above declares its rows first for that.
3. **At `place_rows`, against the rows that it takes:** every capacitor that a
   unit row names has as many units in the unit rows taken as its multiplier,
   and stands in no row of `capacitors`; and an `exclude_fill` that names a row
   holding a unit of a capacitor names every row taken that holds one; a row's
   units are of one extent as drawn; and a capacitor that isn't square has its
   units turned alike in every row taken. Each refusal names the rows, and the
   count or the turns.
4. **After the run:** the centroid guard, with the units' places, and the stubs'
   orders.
5. **At `finish`:** the device counts, unchanged. The placed rows give each
   capacitor's units, summed over the unit rows (`NativeRows.plates`), which
   `place_rows` records as drawn, as it records a capacitor row's multiplier
   today. So `finish` still compares each capacitor's count with its multiplier,
   and says "has 16 devices in the schematic but 15 in the layout".

**DE.4 is the script's statement.** `exclude_fill` takes passive rows beside
rows of cells. A passive row's members are its devices, as
`Layout.exclude_fill`'s are, and a capacitor is a member whole: the host gives
`Layout.exclude_fill` each capacitor once, however many of the named rows hold
its units. `finish` draws one area over the members' box, the channels with
them. Unit rows that state none are refused on gf180mcuD by the check that
`finish` makes today, whose message is to name the rows to state. The rows merge
nothing unasked: `finish` holds NDMY to the bottom plates and the stated areas
and nothing else. One area is at most 15000 µm² (DE.3). The array's whole cell
is 4089 µm² at 5 bits; an array of about 7 bits at this unit would pass the
limit, and no code splits an area.

**LVS sees what it sees today.** Each unit is a capacitor of the unit's width
and length between its capacitor's nets, and LVS merges the parallel units into
the schematic's one capacitor of multiplier 2^k, as it does for the Python's.
The schematic doesn't change. The units' random values in a post-layout Monte
Carlo are dealt by unit, as today.

**The matching check doesn't change.** It measures a group of capacitors from
the drawn cell, recognising each top plate over its bottom plate by the PDK's
layout of it, and never asks the code what it drew
([decisions/signoff.md](../../internal/decisions/signoff.md), "A group of
resistors or of capacitors is measured by the same rules, ..."). So the precise
group's rules, the common centroid, the dispersion, the dummies, the compactness
and the same wiring, and the symmetry test's coupling per unit, read a unit
row's plates as they read the Python's. What changes is what they find, which
[the proof](#the-proof-a-stacked-cdac) holds to today's.

**The lowering: no change is planned, and two things aren't known.** One channel
draws clean in the probe. Not known:

- **A placed row,** the lower side of a channel and the columns' stacks, which
  on gf180mcuD pass the plates' metal. Step 2's first test and step 3's fixture
  show them.
- **Its work on an array:** at 5 bits, 32 legs, 17 tracks and 11 shields in five
  channels, 8 columns and about 65 vias, where a solve has 10 of CP-SAT's
  deterministic units. Step 4 measures it, and that is step 4's real risk.

If either falls short, it is the Stick thread's to weigh, reported with the
graph.

### Turned units

`turned` is a passive row's: a dict of a capacitor to its turn, 90, 180 or 270,
counterclockwise, or a list of capacitors each turned a half
([stick_format.md, Passive rows](../../stick_format.md#passive-rows)). It names
capacitors of the row's pattern, and every unit of a named capacitor in the row
turns so.

- **The unit turns, and its leg doesn't.** The top plate, its cuts, its markers
  and the bottom plate turn about the unit's centre. The leg leaves on the row's
  `legs` side whatever the turn, from the edge of the bottom plate that then
  faces that side, centred under the unit. The channels are between the rows, so
  a leg that turned with its unit would leave towards the next unit, a plate's
  space away. This differs from a row of a capacitor, whose cuts' side turns
  with it: there the side is the drawing's, and here it is the row's, as a row
  of transistors' `sd` is.
- **Turned a quarter, a unit's width runs along y.** A unit that isn't square is
  then as wide as it is long, and the row as high as the unit is wide. The pitch
  and the row's height follow the units as drawn, and so does the rule that a
  row's units are of one extent.
- **All units of a capacitor that isn't square turn alike.** Each is upright or
  turned a half, or each is turned a quarter, in every unit row that holds one,
  as LVS compares one width and one length for all of them. The rows' placement
  refuses the other, at `place_rows`, against the rows that it takes, naming the
  capacitor and the rows that differ. A square capacitor's units extract alike
  whatever their turn, and may differ, as direct drawing's may today. `finish`'s
  refusal of unalike units stays as the last check.
- **LVS's reference swaps a turned capacitor's width and length,** as it does
  for a turned row of a capacitor
  ([decisions/layout_library.md](../../internal/decisions/layout_library.md#resistors-capacitors-and-diodes),
  "A cell records each MIM capacitor and resistor that it turns a quarter,
  ..."). The placed rows give each turned unit's top plate, and `place_rows`
  records it in the cell (`Cell.turned`). LVS compares the cell with a reference
  whose capacitor has its width and length swapped, once, with all its units as
  its multiplier; LVS's own comparison of MIM sizes counts them so; and the
  extraction that post-layout simulation reads gives each unit its own back.
  Nothing of this is new code: a unit row feeds the records that a turned row of
  a capacitor feeds.
- **The plate's reach and the bound follow the unit as drawn.** A unit's bottom
  plate encloses its top plate alike on all four sides, so the deck's plate
  reaches as far past the drawn plate's edge under any turn, and the leg's least
  length, `plate_reach_nm` less that enclosure, is the same. The placement
  computes it from the unit as drawn. The bound is the box of what the row
  draws, turned units and their legs, with the plate's space on the plate's
  layer, and the envelope is measured from the feet, as without a turn.
  GF180MCU's length marker turns with its plate, inside it.
- **The centroid guard counts a unit's place whatever its turn.** It reads which
  rows hold how many of a capacitor's units, which a turn doesn't change.
- **The matching check reads the plates as drawn,** as it does today. What it
  makes of a group whose units are turned, its unit devices' one size among the
  rest, the turned fixture measures.
- **The DAC comparator sees nothing of it.** The capacitor array's units are
  square and its script states no `turned`, so its cell records no turn, and
  nothing that the parent composes changes.

**The turned fixture** is step 3's, as only a script states a unit row: two
capacitors of two units each, 5 µm by 8 µm, a precise group, in two rows over a
tie, every unit turned 90, drawn and held to DRC, LVS with its comparison of MIM
sizes, and the matching test on both PDKs; and beside it the same rows with one
row's units upright, refused. Step 2's own tests hold the turn in the rows'
package: the pitch and the height, the leg's side and least length, the bound,
the cell's records and the refusal; and its first test runs the tight case on
gf180mcuD with a turned unit too.

### Why scripts only, and what a diagram would need

An array's rows are computed: how many there are, what each holds and how many
tracks each channel has all follow from `bits`. A diagram is a text of fixed
rows, and it has no loop; the user's decision that arrays and buses are a
script's ([stick_hierarchy.md](../done/stick_hierarchy.md), decision 06) covers
it. The rows' word is the format's, though, in the declarations that both front
ends write. A diagram's form would be small when a block needs a fixed array, as
a switched-capacitor stage's matched pair, `C1 C2 C2 C1`:

- `capacitor_units(pattern, legs = ...)` among a diagram's rows, its pattern
  written out;
- `contacts(row, net)` of it in straps and wires, which name a passive row's
  terminals by net already;
- `exclude_fill` of a passive row.

They are the Stick thread's front end and expansion. Trigger: the first block
with a fixed array of units whose layout is a diagram.

### Not chosen

- **The bottom plate as terminal `b`,** as `capacitor_unit` gives it. The first
  probe, and R66.
- **A long leg whose foot is a landing,** the plate's space clear of the plate.
  This proposal's first form. Nothing holds a pad within a foot, so a via at the
  foot stood its pad inside the space; and the bound's space holds the pads
  already, as it does for a row of a capacitor.
- **A leg as short as its width on every PDK.** This proposal's second form. On
  gf180mcuD the bound would end 40 nm or more short of the deck's plate, and a
  pad at the bound's space is then inside the deck's.
- **A unit drawn as a capacitor of one multiplier,** its bottom plate's cuts
  beside the top plate and both terminals on the metal above. The tracks are on
  that metal, and on gf180mcuD it is the top metal, so a bottom plate's wire
  couldn't pass under another net's track.
- **Several names in `capacitors`' pattern.** `capacitors("cc", "CC")` draws all
  of CC on one bottom plate, so a pattern of one name would mean two drawings.
- **A unit per device in the schematic.** Rejected when `capacitor_unit` was
  added: the schematic would follow the layout, and simulate more devices.
- **Merging the units' NDMY in the rows.** `finish` would then hold NDMY that no
  statement gives a reason for, which DE.1 asks.
- **A tie that the script places in the corner,** as the Python's tap stands. A
  row is centred on the axis, and a tap that no row draws is outside the IR
  ([decisions/rows.md](../../internal/decisions/rows.md#rows), "Taps are
  rows.").
- **A tie among passive rows for a script alone,** with a refusal in Stick's
  front end of a diagram's. A diagram found the gap and has the word; the
  refusal would be written and kept so that a fixture's workaround stays, and
  the rule would be in two places that must agree.
- **No `turned` on a unit row until a block needs it,** the proposal's
  recommendation, which the user decided against (decision 9).
- **A leg that turns with its unit.** It would leave sideways, into the plate's
  space between two units, where no track stands.
- **Units of a capacitor turned a quarter in one row and not in another, where
  it isn't square.** LVS states one width and length for a capacitor.

## The proof: a stacked CDAC

**Decided (6):** "stacked CDAC" means today's capacitor array, the same
common-centroid grid, drawn by a script as rows of capacitor units that the
rows' placement stacks, with its channels the gaps between them. It doesn't mean
another topology, as units stacked on several metal layers or a split array.

`blocks/cdac/cdac.stk.star` draws it:

- **The grid** is the README's, dealt by the script as `cdac_placement.py` deals
  it. Starlark has no `atan2`; an angle's order within a ring is computed from
  the two differences alone. The port's merge request holds the script's rows,
  as the build writes their declarations, to today's grid at the block's 5 bits,
  and keeps what `cdac_placement_test` checks of the grid.
- **The rows,** from the top down: the unit rows, each with its legs down, and
  the substrate's tie below the lowest channel.
- **The tie reaches `vss` by its rail, continued.** The tie spans the unit rows,
  so it ends left of the columns, which stand right of the array, `vss`'s the
  outermost. The script continues the rail on m1 to the right, under the bottom
  plates' columns on m3, to `vss`'s column on m2, and lands there by a via1 of
  two cuts, as the corner's tap lands today: a segment with `continues = True`
  from a terminal at the rail's end, which a script writes of a tap row's rail
  today.
- **The routing** is today's: a track for each bottom plate's net of the row in
  the channel below it, on the metal above the bottom plates; a shield on `vss`
  at each edge of each channel; each row's top plates joined by a wire over them
  to the top plate's column.
- **Its single cuts name their vias.** The Python states the bottom plates' nets
  and `vss` single whole, which only its check reads: direct drawing draws the
  cuts that each call asks, two at each unit's escape and at the tap's landing,
  and one where a track or a shield lands on its column, at the columns' least
  pitch. A script's single cuts are its parameters', and one of a net whole
  makes the lowering skip the second cut at every via of the net. So the
  parameters state the column landings alone, by name (`at`), 17 tracks' and 11
  shields', for today's reason. The escapes, the top plates' landings and the
  tie's keep two cuts, and the exceptions file's counts by net and cut layer
  stay what they are.

**What the DAC comparator holds it to.** Its diagram places two arrays under the
comparator and isn't to change:

- `top` is a column on m3 over the cell's height, near one side: it meets the
  comparator's input at the top edge, and is passed through at the bottom edge.
  Today its middle stands 0.165 µm (sky130A) and 0.22 µm (gf180mcuD) in from the
  cell's edge, under an input at 0.65 and 0.59 µm from the axis, and the arrays
  are 0.97 and 0.74 µm apart: twice the difference. A pin further in by some
  length brings the arrays nearer by twice that, and the rules between their
  facing shapes refuse the placement before the cells overlap. So the pin stands
  no further in than today.
- `vss` is a column on m2 over the cell's height at the outer side, which the
  parent's ground column stands on.
- Each bottom plate's pin is a column on m3 over the cell's height.
- The cell states its fill's exclusion, which the parent merges with its twin's.
- The cell is at least as wide as the SAR ADC's column, 37.575 and 57.58 µm, and
  its area is at most its requirements' caps, 2237.5 and 4993.75 µm², against
  1801 and 4089 µm² today.

**Decided (7): it replaces `cdac_layout.py`,** if it holds what the Python
holds. The port's merge request renders the tables at the commit before it and
after it, and replaces the Python only if:

- the spec passes on both PDKs, DNL, INL, the gain and the capacitance against
  the stage's load, with no new entry in the exceptions file. The gain is the
  tight one: 0.974 against 0.97 on sky130A today, set by the top plate's 18.1 fF
  to `vss`;
- the matching and symmetry tests list no shortfall that today's file doesn't;
- DRC and LVS pass, and the sign-off table has no line worse, its redundant
  cuts' counts the same;
- the DAC comparator draws on it with its diagram unchanged, and its whole
  sign-off table has no line worse: DRC, LVS, the symmetry and matching tests,
  and the redundant cuts' counts, which it holds of the arrays' vias too.

The Python's two files and the placement's Python test then go, and one of
direct drawing's two block users with them.

**Accepted (12):** the port (commit 8931a6743) held the spec, LVS, DRC and the
DAC comparator, and the matching and symmetry tests listed the same rules and
pairs as today's, but some of their figures moved further from today's, and the
user accepted them on 2026-11-23: the rows' plates 8.98 µm apart on gf180mcuD
against 8.79; the top plates' wiring spread 49.9 % and 48.3 % against 48.7 and
46.3 %; the bits' worst coupling spread 6.22 and 3.12 times its limit on sky130A
and gf180mcuD against 5.97 and 3.09; sky130A's gain 0.9714 against 0.9738, a
margin of 0.0014; CO.6iii's findings outside the matched cuts' scope 107 and 276
against 2 and 66, from the tie's contacts; and gf180mcuD's top pin 0.28 µm in
from the cell's edge against 0.22, the DAC comparator's seam 0.62 µm against
0.74. The spec passes, and each shift is within a rule that already fell short
or outside its check's scope. The array's README and blocks.md's capacitor-array
decision give them.

**Otherwise it is a specimen in `framework_tests`,** held to DRC, LVS and the
matching test's measures, beside the folded cascode's cut, and `blocks/cdac`
keeps its Python. A second target in `blocks/cdac` would be a second array to
qualify that nothing uses. The merge request then says which condition failed
and by how much, and that is a finding about the feature.

Ledare's own proof doesn't wait for the CDAC: step 2's rows and step 3's word
each have a fixture of their own, the two-bit array above, drawn and checked on
both PDKs.

## The documentation step

**Decided (10):** each limit is written where a writer meets it, and never in a
list of its own.

| Kind of limit | Where | Rows |
| -- | -- | -- |
| A diagram's alone, which a script says, or likely says | A sentence in [stick_format.md](../../stick_format.md)'s section of that word, naming the script's word | R3, R16, R28, R30, R38, R46, R53, R55, R56, R57, R59, R61 |
| One that a script shares, the rows' or the lowering's | [layout.md](../../layout.md) or [lowering.md](../../lowering.md), at its section, and stick_format.md where a writer meets it | R39, R47, R50, R58, R63; R66 until it is fixed |
| A script's alone | [procedural_layouts.md](../../procedural_layouts.md), at its section | R65 |
| An accepted choice | A decision entry in [decisions/routing.md, Stick diagrams](../../internal/decisions/routing.md#stick-diagrams), with its reason and the trigger that reopens it | R1 with R22 and R23; R6 with R54 |
| One block's cost | The block's README, or its diagram's `why` | R17, R18, R20 |
| A fix that waits | The block's README and the guide's section, naming the trigger | R33, R45, R60 |

Most of these sentences exist: the table above links each. Step 1 writes what is
missing:

- **Rows with no text:** R47, R55, R61 and R63, as the review found, and R39,
  whose entry in framework_feedback.md went with that file's trim. R55 and R63
  are probed first, with `stick_check` on the case of commit ef898cae8 and a
  variant of `tapping_upright.stk` whose child fills m3; a row that no longer
  fails is closed as fixed, not written.
- **Rows whose text names no script word,** where a script says it: R16, R28,
  R38, R53, R56 and R59 each gain a clause.
- **Triggers:** R33, R45 and R60 in their blocks' READMEs, R58 in lowering.md.
- **R65's sentence** in procedural_layouts.md, with the placer's column as what
  to write instead.
- **R66's sentence** in lowering.md's "Lowering boundary and limits", as a
  defect that is known and whose fix is the Stick thread's: a pin that is a MIM
  capacitor's bottom plate isn't to be given, and why.
- **R39's sentence** says what is left of it: a row's own contact's cut is its
  net's to state, where a routing via's is named. Since the user's decision of
  2026-12-06 it says that such a cut needs no statement where its size sets it.

**Decision entries,** each one bold sentence with its reason, what it rejects
and its trigger:

1. A free end's length is the lowering's (decision 2). Rejected: a gap statement
   that names an `end()`, which needs a least distance in the IR. Trigger: a
   block whose symmetry check fails on an unplaced end. It edits the entry "A
   wire's free end, `end()`, needs an image ..." rather than adding one beside
   it.
2. No statement holds two tracks at mirror heights whatever leaves them (R6,
   R54). Both blocks pass their symmetry checks. Rejected: a statement of two
   tracks' heights by name, which would pair what the rule of directions exists
   to refuse, a point with one whose metal leaves it another way; and loosening
   that rule, which every other pairing relies on. Trigger: a block whose
   symmetry check fails for it.
3. Picking one of a cell's several pins is a script's (decision 4). Rejected: a
   part counted from an end, for a row of cells or a row with no `|`, which
   would close R3, R28, R46 and most of R57 with one word, and which no diagram
   needs while the SAR ADC's top level is a script's; and a list of pins in
   `pass_through`, for the same reason. Trigger: the first diagram parent that
   needs one pin of several.
4. A row of capacitor units is a script's (decision 3), in
   [Procedural layouts](../../internal/decisions/routing.md#procedural-layouts).
   It is written by step 3, with the feature. The rows' two decisions, the unit
   row, with its leg's length and its turn, and the tie among passive rows, for
   a diagram too, are step 2's, in
   [decisions/rows.md](../../internal/decisions/rows.md#rows), which edits "Taps
   are rows."

**The review's leftovers.** Four, of which three remain:

1. Six landings cases say "a strap takes no pin" in a `why`, nine times, false
   since a strap takes one. The cases adopt the strap's pin, or their `why` is
   corrected. Step 6.
2. The crossings quad is one diagram per PDK, though an end takes `when` now.
   One diagram. Step 6.
3. stick_format.md's "Stating a choice" says that
   `most_gap(outp_step, outn_step, 340)` holds the resistor preamp's steps. The
   block states none: the text says "would hold". Step 1.
4. framework_feedback.md's entry on the power switch's substrate tap went with
   that file's trim. Nothing to do.

**The private table** is cut to a pointer to this file once step 1 merges. That
is the orchestrator's.

## The DAC comparator's rail pins (R60)

The probe read the block's built cells on both PDKs and placed each in a row of
cells, as a parent would:

|  | sky130A | gf180mcuD |
| -- | -- | -- |
| `vdd`'s pins | two, m1, 32.8 µm × 0.32 µm, x −38.06 to −5.26 and 5.26 to 38.06 | two, m1, 51.175 µm × 0.5 µm, x −58.175 to −7 and 7 to 58.175 |
| `vss`'s pins | two, m1, 32.8 µm × 0.32 µm, at the same x | two, m1, 51.055 µm × 0.38 µm, x −58.175 to −7.12 and 7.12 to 58.175 |
| The cell | x −38.06 to 38.06 | x −58.175 to 58.175 |
| A parent's row of cells reads each as | a terminal | a terminal |

So it is as the review read it. Each supply is two pins, one each side of the
comparator, and between them is the comparator's own rail, the child's metal,
which no pin of this cell covers. The rows call a pin a rail only where it spans
its cell from edge to edge, so a parent finds four terminals and no rail to
continue: it can land on each by a via, and can't take the supply on at the
rail's width to its own edges. The supply is one conductor through the cell all
the same.

The probe didn't draw a parent's wire on them. An unfinished block can't be a
child of another block's target, in `scratch/` either, so the parent would be a
hand-built layout, and the rows' reading already decides what a wire may do.

**The fix, for when it is built:** a wire that continues a row of cells' rail
pin to both edges with `pin = True` exports one pin, the rectangle of its two
runs and the child's rail between them, where the three are one rectangle; the
child's metal is copied into the pin as `pass_through` copies a child's pin. It
moves the DAC comparator's pins and golden and no metal. A script's
`export(..., parts = [...])` would take a cell's rail pin among its parts, which
it refuses today.

**Trigger:** the DAC comparator's first parent, the SAR ADC's top level. Step 1
records it in the block's README, at "one each side of the comparator", and in
stick_format.md's Rows of cells, where a continued rail's two pins are stated.

## Steps

Each is a merge request. "This thread" is the orchestrator's agents. The
lowering and Stick's front end and expansion are the Stick thread's.

| Step | What | Size | Owner |
| -- | -- | -- | -- |
| 1 | **Docs: the limits where their writers meet them.** The sentences, the triggers and decision entries 1 to 3 of [the documentation step](#the-documentation-step), after its two probes; leftover 3 | Small: about 90 lines in six docs and five READMEs. No code | This thread |
| 2 | **The rows: capacitor units, and a tie among passive rows.** It reads `plate_reach_nm` for the leg's least length and the pads' place, a field that is alone in commit 2137f2e4f, the first of the Stick thread's `t3/lowering-mim-plate-landing`: it stacks on that commit if it hasn't merged. Its first test is the second probe on a placed row, with DRC on both PDKs, and the three misses beside it; and, on gf180mcuD, DRC on the shortest leg that the row allows with the first pad at the bound's space, one track and no shield, upright and with a unit that isn't square turned a quarter, and the placement's refusal of a leg one grid step shorter. Then `capacitor_units` in the declarations and the rows' placement, with its legs, contacts, count, envelope and bound, and `turned` with its records and its refusals; the tap rule lifted, with a script's fixture and the diagram `mim.stk` without its dummy NMOS, its golden moved. Tests in the rows' package; rows.md's two decisions; layout.md's section, and stick_format.md's Rails | Medium to large: the rows' crate and its Python twin, the turn about a third of it. One fixture's golden moves; no block's layout does | This thread; the Stick thread reads the diagram's fixture |
| 3 | **Scripts: the word, `exclude_fill` of passive rows, and the checks.** The host's `capacitor_units` and `contacts` of a unit row; `exclude_fill`'s passive rows in the host and the drawing step; the checks at `place_rows`; the units' places in the centroid guard; the refusal of a via on a foot, and of a stub whose via no order holds below its row's bound on the plate's layer, with a test of each case: none, reversed, kept to other layers, and `own`. The word's `turned`. Two fixtures drawn, each with DRC, LVS and the matching test on both PDKs: the two-bit array, and the turned one, units of 5 µm by 8 µm turned a quarter, with its refused twin. procedural_layouts.md; decision entry 4 | Medium, with a second fixture's checks. No block's layout moves | This thread |
| 4 | **The CDAC from its script.** `cdac.stk.star`, with its single cuts named in the parameters; the tables before and after, the DAC comparator's too; the Python and its test deleted, or the specimen. Its merge request reports the decide pass's and the draw pass's work, in CP-SAT's units, and their wall times on both PDKs. The DAC comparator's golden moves | Medium, and a full requalification of the CDAC and of the DAC comparator's sign-off | This thread; the Stick thread if the lowering falls short |
| 5 | **The RC low-pass from a diagram** (decision 8): a row of its resistor, a row of its capacitor and three columns, as the Miller OTA's compensation is drawn. `rc_lowpass_layout.py` goes, and `Layout`'s direct drawing has no block user once step 4 has replaced the array's | Small: a diagram of two rows, and a requalification | This thread |
| 6 | **Stick's cases: the landings' strap pins, and the quad as one diagram.** Leftovers 1 and 2. Its merge request says what moved in `ledare/layout/stick/cases/` and why, and the Stick thread reads that part before the train | Small. The cases' goldens move | This thread |

Steps 1, 2, 5 and 6 start at once, side by side. Step 3 follows 2, and 4 follows
3\. R60's fix is no step: it waits for its trigger. R66's fix is the Stick
thread's, and is under way; step 2 needs its first commit alone.

## Appendix: the probes

Run at 121a1036f, from `scratch/`, which git ignores. Each is a `py_binary`
tagged `manual` and `no-typecheck`.

**The rail pins** (`scratch/rail_pins`). It reads
`dac_comparator_<pdk>_cells.binpb` and `_circuit.binpb` from `bazel-bin`, the
block's outputs not being visible to another package, lists the top cell's pins
on `vdd` and `vss`, and places the cell as the one instance of a row of cells
through the rows' test helper (`ledare.layout.rows.testing.place`), printing the
row's contacts on those nets with their kinds. Its figures are the table's
above.

**A unit's bottom plate** (`scratch/unit_stub`, `probe`). It draws two units of
one capacitor with `Layout.capacitor_unit`, 3 µm on sky130A and 5 µm on
gf180mcuD, a bottom plate's space apart, and lowers a graph of two pins, two
vias, a stub down from each pin on the bottom plate's metal and a track between
the vias on the metal above (`apply_lowering`). Twice:

| The pins | sky130A | gf180mcuD |
| -- | -- | -- |
| The bottom plates | Draws. Each via against the plate's lower edge at the corner nearest the other unit, its m3 pad 0.72 µm wide, 0.2 µm past the plate's side | Draws. Each via on the plate, at its side nearest the other unit, 0.33 µm from the top plate, its pads 50 nm past the plate's side |
| The foot of a leg 1.5 µm long, drawn first | Draws. Each via at its foot, centred under its unit; pad 0.72 µm wide on a leg of 0.32 | Draws. Each via at its foot, centred; pad 0.38 µm wide on a leg of 0.28, its upper edge 0.965 µm from the plate |

The same graph with a native access at each pin drew the same shapes.

**A row's leg, bound and channel** (`scratch/unit_stub`, `probe2`). It emulates
what a row of units would give the lowering, and runs DRC
(`drc_check.drc_report`, the PDK's deck and Ledare's own) on a cell of every
shape drawn, with one NDMY over the units on gf180mcuD:

- four units, `C1 C2 C1 C2`, of two capacitors of two units each, a bottom
  plate's space apart, each with a leg as wide as a one-cut pad is across, 0.48
  µm long on sky130A and 0.42 µm on gf180mcuD, which the tight case below shows
  to be 40 nm short;
- pins: the legs' feet, the top plates' pads, and two `vss` columns on the metal
  above, left and right of the row;
- an object for the row's bound, the box of the units' and legs' conductors,
  with the bottom plate's space, 1.2 µm, on the plate's layer;
- a graph of a stub down from each foot to a via, a track for each net, the top
  plates joined by a wire over them, two shields between the columns, and one
  order from the top down: the bound, a shield, C1's track, C2's track, a
  shield. Stubs at their layer's least width, and at the leg's.

|  | sky130A | gf180mcuD |
| -- | -- | -- |
| Draws | yes, both stub widths | yes, both |
| DRC | 0 violations | 0 violations |
| DRC's guideline markers, each run | 0 | 108, which are no violations: 12 of DMF.5, route end pads, 4 on Metal4 and 8 on Metal5; 8 of V4.3iii, the lower metal's enclosure of a Via4 on every side; 88 of V4.4iii, the upper metal's |
| A pad of the plates' metal | 0.72 µm × 0.38 µm, 1.2 µm below the bound, 1.68 µm from its plate | 0.38 µm × 0.8 µm, 1.515 µm below the bound, 1.935 µm from its plate |
| The upper shield, below the bound | 0.625 µm | 0.46 µm |
| The tracks, below the bound | 1.24 and 1.92 µm | 1.695 and 3.215 µm |
| Routed metal of the plates' layer, from an unlike net's plate | 2.68 µm or more | 4.16 µm or more |

The same probe run on the first probe's drawing, the plates as the pins, with
the top plates joined:

|  | sky130A | gf180mcuD |
| -- | -- | -- |
| DRC | 0 violations | 24: MIMTM.1, bottom plate's space, 10; MIMTM.2, the plate's overlap of the via below it, 11; MIMTM.5, the top plate's space to a via on the bottom plate, 3 |
| DRC's guideline markers | 0 | 52: 4 of DMF.5 on Metal5, 4 of V4.3iii, 44 of V4.4iii |

**The tight case** (`probe2`'s `tight`): the same row with the upper shield left
out, so that C1's pads stand the bound's space, 1.2 µm, below the feet, and a
leg of a stated length:

| The leg | The pad, from the drawn plate | sky130A | gf180mcuD |
| -- | -- | -- | -- |
| 0.28 µm (gf180mcuD), 0.32 µm (sky130A) | 1.48 µm, 1.52 µm | 0 violations | MIMTM.1, 4 |
| 0.42 µm, as the row case's | 1.62 µm |  | MIMTM.1, 4 |
| 0.44 µm | 1.64 µm | 0 violations | MIMTM.1, 4 |
| 0.46 µm | 1.66 µm | 0 violations | 0 violations |
| 0.48 µm | 1.68 µm | 0 violations | 0 violations |

The four are C1's two pads; C2's, a track lower, are clean at every length. On
gf180mcuD the top plate stands 0.6 µm inside the bottom plate, so 0.46 µm of leg
is 1.06 µm from the top plate, and 1.66 µm is that and the 1.2 µm of space.

The guideline markers are the DRC package's guideline outputs, which a report
keeps apart from its violations. They go with the units more than with the
routing: 108 for four units and 52 for two. The probes draw no `finish`, where
G13 pads the ends of cuts' lines, so what a finished cell's sign-off makes of
them isn't shown here; step 3's fixture and step 4's tables show it.

What neither shows: a row that the placement placed, the lower side of a
channel, a column's stack, LVS, and the lowering's work on 32 units.
