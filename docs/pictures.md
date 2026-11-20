# Routing pictures

A routing picture states a block's routing on its placed rows, the way you'd
sketch it: which contacts are collected onto which track, where columns rise,
where vias are, and what lies above, below, left or right of what. Positions
mean order and nothing else: there are no distances, and columns aren't to
scale. Python still places the rows and chooses sizes; the picture replaces the
routing construction (see [lowering.md](lowering.md)).

`parse` reads a picture, `expand` turns it into the routing IR on the block's
placed rows (its things and spatial orders), and `draw` lowers that as a
diagram's or a script's ([lowering.md](lowering.md)). Block code imports them
from `ledare.layout.routing.pictures`. The blocks drawn so far are the examples:
`blocks/{folded_cascode,resistor_preamp}/*_layout.py` and
`blocks/ota/ota_low_offset_layout.py`; the mirror bank's, the first ported, the
buck stage's, the current DAC's, the power switch's, the current mirror's, the
preamplifier's, the OTA's, the inverter's, the Miller OTA's, the voltage
divider's, the StrongARM's and the double tail's draw from their stick diagrams
([proposals/stick_blocks.md](proposals/stick_blocks.md)). The design and its
history are in [proposals/routing_pictures.md](proposals/routing_pictures.md).

Pictures are written in ASCII, or edited with ASCII characters, and kept in
Unicode, which `bazel run //:format` writes column for column but for labels'
arrows (see [Writing](#writing)). The parser reads both, and its errors give the
line and column.

## Lines

Every line of a picture is one of these:

| Line | Looks like | Means |
| -- | -- | -- |
| Header | Only single capital letters, as the first line | Names the columns below each letter, once each. Names are for symmetry declarations, stacking and talking about the picture; they draw nothing. |
| Row band | `name [ ... ]`, then more lines with brackets in the same columns | One placed row: of transistors, of taps, of resistors or of a capacitor (see [Passive terminals](#passive-terminals)). Bands are drawn in placement order and every placed row is drawn. The brackets are the row's horizontal extent: columns outside them are outside the row, and a run may pass through a bracket to leave the row. A blank bracketed line is a spacer. Where frames of rows stand side by side, a line holds a row of each, the margin a field per frame (see [Frames side by side](#frames-side-by-side)). |
| Channel line | No brackets | One track level in the channel between the rows above and below it. Lines are ordered top to bottom as drawn. |
| Named channel line | A name in the margin, no brackets | A channel line that overlays and `within=` can refer to. |

Anything after `#` is a comment, such as the row's devices after a band
(`]  # M3 M3 M4 | M4 M3 M3`). Comments aren't part of the picture, and may stand
where a column is on other lines.

Every header letter stands over a column drawn on at least one line of that
picture. An overlay leaves out letters for columns it does not draw; the base
picture still supplies the composition's column names.

Header names draw nothing. Renaming or swapping two of them changes only what
the symmetry declarations and stacking read; to move a column, move its drawing,
which the edit tool's `move-column` and `swap-columns` do (see
[Reading and editing](#reading-and-editing)). In a stack of pictures, each
picture's header is not one of its lines, and the lines run on from one picture
into the next.

## Wires

Each layer has one line style in both directions:

| Layer | Horizontal | Vertical | Bends and tees |
| -- | -- | -- | -- |
| m1 | `─` | `│` | `┌ ┐ └ ┘ ├ ┤ ┬ ┴ ┼` |
| m2 | `━` | `┃` | `┏ ┓ ┗ ┛ ┣ ┫ ┳ ┻ ╋` |
| m3 | `═` | `║` | `╔ ╗ ╚ ╝ ╠ ╣ ╦ ╩ ╬` |
| m4 | `┅` | `┇` | as m2 |
| m5 | `┄` | `┆` | as m1 |

- **`•` is a via, the only place where layers connect,** with `◆`, a via that
  lands a column on a collector's track (see **Landings on a track** under
  [Labels](#labels)). A via joins the runs that touch it, on whatever layers
  they are, so two vias never touch: vias a line or column apart are separated
  by a run if they connect and by a space if they don't, even where an overlay's
  run passes between them, or one of them is an overlay's. Stacked vias are one
  `•`. A via that a run of another layer passes over without joining it is drawn
  in an overlay (see [Composing pictures](#composing-pictures)).
- **Bends and tees** join runs of one layer, in that layer's style.
- **Crossings don't connect.** Where box drawing has a glyph for the pair, a
  crossing shows both lines: `┿` and `╂` for m1 or m5 across m2 or m4, `╪` and
  `╫` for m1 or m5 across m3. Elsewhere it shows the upper layer's line and
  interrupts the lower one.
  - Those glyphs say neither line's layer, so each run must also show in a cell
    of its own, drawn in its line. Where the upper run has no such cell (a
    one-cell jog), the crossing shows the upper line instead.
  - A run hidden under a crossing must show on both sides of it: a run that
    ended out of sight would look like a tee onto the upper run, and a tee reads
    as a junction. It may pass under a stack of crossings, and may leave the
    picture at its top or bottom edge, to continue in a picture stacked or
    overlaid on it.
  - A run can't pass under a label, but an overlay's can. A column across a rail
    is drawn in its own line; the rail shows on both sides.
- **A rail** is a tap row's native m1, drawn `─` and named by its net on its
  line: `vss [──────── vss ────────]`. Every `─` on that line is the rail, so a
  via (a landing on the rail) or a column may interrupt it, and the line holds
  no other m1; where frames stand side by side, every `─` in its frame's
  columns, and in a gap between frames those that go on from its bracket (see
  [Frames side by side](#frames-side-by-side)). A run can't end at a rail; it
  lands on it with a via (see [Landings on a rail](#landings-on-a-rail)). Named
  as a port, `── @vss ──`, the rail is the port's pin (see
  [Rails to the cell's edges](#rails-to-the-cells-edges)).
- **Every run ends at something:** a via, a bend, a label or a port, an arrow to
  the cell's edge (see [Pins at the cell's edge](#pins-at-the-cells-edge)), or,
  for a vertical run, the top or bottom edge of the picture; or at nothing, with
  `◦`, where its image under a symmetry declaration holds it (see
  [Ends at nothing](#ends-at-nothing)).

The lowering doesn't generally treat an entire same-net path as one conductor
for spacing. A direct run joins the objects on that run; a path through bends or
other objects may still require spacing between them. So do a row's metal and a
run of its net that the routing joins to it only through another layer, such as
an `m1` run from a via on an `m2` track that a gate's landing joins: the run
keeps `m1`'s space from the gate's metal, and the completion relates the two as
it relates two nets' shapes.

## Labels

A passive row, of resistors or of a capacitor, has labels of its own, its
devices' terminals (see [Passive terminals](#passive-terminals)). A bundle label
names contacts of a row of transistors: `net.sd` is all of the row's
source/drain contacts on `net` (a row doesn't tell source from drain), and
`net.g` all its gate contacts. A net named after a terminal, as the schematic
names an unnamed internal node (`M1.d`), is written with its dot: `M1.d.sd`; the
kind is always the last part. The row isn't written:

- In a band, it's that band's row.
- On a channel line, the arrow decides: `↑` is the row below, whose escapes rise
  into the channel, and `↓` the row above.

The arrow is part of the label, written against its word (`x.sd↑`, `x.g↓`,
`x.sd↕`), and says which way the m1 leaves the contacts. A label touches a run's
end or a via directly or one space away; a run or a via further off is not
touched. What a label does depends on what it touches:

| Touches | Is | Draws |
| -- | -- | -- |
| A horizontal run | A **collector** | The contacts' m1 escapes and vias onto one track, of the run's layer, on the arrow's side of the contacts. The track runs from the label to its first via (see below), or, with no via, across all the contacts. A via touching the label's other side is the collector's end contact, not an access. Between labels of the rows either side of a channel line, both rows' contacts (see **One track for two rows** below). |
| Only a via | An **access** | One contact's escape to that via, on the arrow's side. A bundle of several contacts is labelled once per contact, the labels taken left to right. |
| A vertical m1 run | A **stub** | To a via that is a collector's contact, m1 from the label's contact straight above or below that via. To any other via, an access landing there. Between two rows' labels, a strap from each contact to the one facing it. A stub's label needs no arrow: the run says which way it goes. |
| Nothing, in a band, with `↑` or `↓` | **Rail straps** | Every contact strapped on m1 to the rail of the tap row on that side, next to the band. |
| Nothing, in a band, written `net.sd+g` | A **diode connection** | Every sd contact strapped on m1 to the gate bar beside it (or to a joint), and the bars joined. |
| Nothing, on a channel line, with `↕` | A **join** | Every contact of the row below strapped on m1 to the facing contact of the row above. |

Annotations, the last three, have no position: which line of the band or channel
they're on, and in what order, means nothing. Their straps aren't drawn, even
where they cross a channel's tracks.

**An access on a narrower finger.** Where a row's fingers differ in width, a
contact on a narrower one stops short of the widest's on the side that it
escapes to. An access's landing there, drawn on the nearest line beside the row
in its columns, is ordered beyond the row's bound, as anything there is (see
[What the expansion adds](#what-the-expansion-adds)); drawn further out, past
what stands nearer in other columns, nothing may order it beyond the row, and
then it, and a track there, may stand inside the row's outline, over the
narrower fingers: the folded cascode's tracks from MB6's and MB2's drains run
over their fingers in the NMOS cascodes' row. Explain says so in the access's
note ("on a finger narrower than the row's widest, and nothing orders its
landing beyond the row").

**Which vias are drawn.** A collector's label stands for its contacts, each with
its escape and its via, and none of those is drawn. A `•` on a collector is the
contact that something else connects to: a spine rising to a column, a feed
leaving for one, or a stub. Which contact it is depends on the labels:

| Labels | The `•` is |
| -- | -- |
| On the left only | the last contact |
| On the right only | the first contact |
| On both sides | the middle contact (for an odd count; a spine rising on a higher layer may use the gap between the middle two) |
| Touching a label (`• net.sd↑`) | the collector's end contact on that label's side: its first for a left label, its last for a right one |

A run continuing past that via is a separate wire, a feed. A `◆` on the track is
none of these and isn't counted among them (see **Landings on a track** below).
Through a `•`, a column meets a collector at its spine or at a feed's via:
`expand` refuses one at an end contact touching a label, whose via joins the
track alone (`•━• net.sd↑` joins it through a feed).

**One track for two rows.** On a channel line, a `↓` label names the row above
and a `↑` label the row below, so a run between two labels of one bundle,
`t.sd↓ ━━━ t.sd↑`, collects both rows' contacts onto one track: the row above's
escape down to it and the row below's up, each on its label's side. Here a
pair's sources and a tail's drains share a track (`shared_tracks_test.py`), and
the column on the axis rises from its middle contact, the third of five, the
pair's second; the two quads of `crossing_cases.py` collect the lower quad's `t`
and the tail's so, as the rows engine did:

```text
          A          T          B
             i1.g↑ • ║ • i2.g↑
pair    [            ║            ]  # M1 | M2
          • t.sd↓ ━━━•━━━ t.sd↑ •
tail    [                         ]  # M0 | M0
vss     [────────── vss ──────────]
```

- The track's contacts are both rows' together, left to right as the rows place
  them, and the table above applies to them: the `•` at a label is the track's
  first or last contact, whichever row's it is, and a `•` between the labels its
  middle one, or the gap between its middle two. So which label stands left
  means nothing: `t.sd↑ ━━━ t.sd↓` says the same, and is the other's mirror
  image.
- Each label stands for its own row's contacts, which explain lists under it,
  and a via's note says which of its row's it is:
  `• qd+tail.t.sd.collect's via at contact 1 of 7, qd's contact 1 of 5 (x -3.20)`.
  Each row's vias and escapes are drawn at its label, which messages and the
  orders that the lowering completes name them by.
- The track reaches from its first contact to its last, a via on each, and is
  ordered against what the picture draws beside it, above and below, as any
  collector is; each via stays clear of other nets' metal of either row in its
  contact's lane, as a collector's vias stay clear of native metal.
- A track draws a via on each contact, and the contacts fix the vias' x, so
  neighbours must stand a via's pitch apart: their cuts and their `m1` pads a
  spacing apart, 0.52 µm on gf180mcuD and 0.40 µm on sky130A. One row's contacts
  of a net stand further apart; the two rows' may not. `expand` refuses two
  whose windows overlap across x, and `draw`, which has the PDK's rules, two
  that the lowering's proof can't keep apart, naming both contacts, their rows
  and their x, on the PDK that places them so. Collect such contacts on two
  tracks; one via for both, as the rows engine drew one between close straps
  (proposals/routing_pictures.md, gap 8), isn't drawn yet, and contacts that
  face each other at one x can be strapped on m1 with a join or a stub.
- One row's collector escapes on one side: on a band's line, where both labels
  name the band's row, labels with arrows that differ are refused.
- The labels stand at both ends of the run: one that ends at a via which the
  other row's label touches is refused, as it doesn't say where the track ends.
  So is a label of another bundle of the net at the run's end
  (`t.sd↓ ━━━ t.g↑`), which would otherwise draw nothing.

**Landings on a track.** A column of another layer lands on a collector's track
with `◆` (ASCII `%`) where it meets the track: a via from the track's layer to
the column's, which takes no contact. Its pad on the track's layer is the
track's metal, as a landing's pad on a rail is the rail's (see
[Landings on a rail](#landings-on-a-rail)). The track runs through it, and the
lowering keeps it on the track's line, at or between the x of the track's first
and last contacts, where its column's other orders put it, ordered against none
of the contacts, their escapes or their vias. So a track takes as many landings
as it needs, anywhere along it, and the rules above for `•` (first, last,
middle) don't count them. The preamplifier's picture collected its tail's six
drains on one track, which its columns A and Z landed on (its diagram,
`blocks/preamp/preamp.stk`, writes them in brackets with the drains since):

```text
                  A         B      C
tail    [         ║         ║      ║  vss.sd↓            ...  ]  # M5 M0 | M0 M5
         tail.sd↓━◆━━━━━━━━━║━━━━━━║━━━━━━━━━━━━━━━━━━━━ ...
          ibias.sd↓ ━━━━━━━━║━━━━━━║━━━━━━━━━━━━━━━━━━━━ ...
```

- A landing stands between the track's labels, or between its one label and its
  end contact (`t.sd↓ ━◆━━•`), the track drawn on both sides of it. `expand`
  refuses one off a collector's track (on a wire that no label collects, on a
  feed, or on a rail), at the track's end, with nothing above the track's layer,
  or under a column below it (a stub lands on its contact's via), and a label
  touching one, each at its cell.
- A rail keeps `•` for its landings: a rail draws no contact, so a via on it can
  only be a landing, where a `•` on a collector's track is a contact's via or a
  spine.
- Its cut may stand on a contact's via, wholly or in part: gf180mcuD and sky130A
  stack vias, and neither has a rule between via1 and via2. Where a process's
  rules keep the two apart, the lowering refuses the landing, naming it and the
  rule: it would stand in one gap between contacts, which nothing says, and the
  lowering doesn't choose.
- Explain notes each landing
  (`L33C19  ◆ landing.A.tail+1: lands on tail.tail.sd.collect's track, m2 to m3, where its column stands, from the track's first contact to its last`).
  `landing_cases.py`'s TRACK lands two columns between a track's contacts, which
  `:landings_check_test_<pdk>` checks with DRC and LVS.

**Ports.** `@net` exports the wire it touches as the block's pin of `net`: a run
it sits on (`━━@out━━`) or ends at (`@inp ━━•`), a column it stands right beside
(`║@out`, `@ •` beside `║`), or, after an annotation (`vss.sd↓ @vss`), the first
of its straps. `@` alone takes the net from what it exports. A port's net that
disagrees with the conductor's is an error.

- The pin is that one wire, between the vias or bends at its ends, not the whole
  conductor.
- Where along a run a port stands doesn't matter. On a collector's track, which
  is a wire between each pair of contacts, a port exports the first of them.
- Beside a stub that straps two rows' contacts, a port exports the first strap,
  left to right.
- A port holds nothing in place. A run's end at a port alone (`@inp ━━•`) lies
  where an order against what faces it puts it, as the double tail's picture's
  inputs' ends did, or, where a symmetry declaration or an arrow has the
  lowering shorten the wires, as near its run's other end as the orders allow,
  as the OTA's do. Where neither places it, `draw` refuses it, naming its cell.
  An arrow to the cell's edge, a label, or a via that joins something placed
  places it; the port may stand anywhere on the run.

## Passive terminals

A row of resistors (`resistors("R1 | R2", name="loads")` among the rows that
`place_rows` places, see [layout.md](layout.md#rows)) is a band like any row's.
Its labels are its resistors' terminals, by the schematic's names: `R1.a`,
`R1.b`. Its last line is its tap's rail, their body, named by its net, which
takes landings, goes on beyond the row's brackets and to the cell's edges, and
is a port's pin, as a tap row's rail does (see
[Landings on a rail](#landings-on-a-rail)). The chain of
`ledare/layout/routing/pictures/resistor_cases.py`, four unit resistors turned
alternately, as the voltage divider's are:

```text
                V                  O
top             ↑                  ↑
                ║@vin              ║@out
chain     [ R0.a•   R1.b ──────────•────────── R2.a    R3.b ──]─•
          [                                                   ] ┃
          [ R0.b ── R1.a           R2.b ── R3.a               ] ┃
          [──────────────── @vss ─────────────────────────────]─•
```

- **A label of a terminal stands within its row's brackets, and has no arrow:**
  nothing escapes from a terminal. One at its resistor's top stands on the row's
  first line; one at its bottom on a line below that, above the rail's, so that
  what the picture draws at the bottom terminals stands below what it draws at
  the top ones. Which end is the top, `flipped` says (here R1 and R3 are turned
  over).
- **A via that touches a terminal's label lands on the terminal**, anywhere
  within its metal, as a landing on a rail does: a via from the terminal's
  metal, `m1` at a resistor's head, to its top layer, whose pad on `m1` the
  terminal holds. Placement draws each terminal's `m1` as large as a via's pad
  either way, which a head's own isn't. `R0.a•` is vin's column's foot. `expand`
  refuses a landing that joins `m1` alone.
- **A run that touches a terminal's label starts at the terminal**, on its
  metal: a wire from a pin of the terminal, whose window holds the wire's end. A
  run between two terminals' labels joins them (`R0.b ── R1.a`), and one on
  another layer is refused.
- `expand` refuses a terminal's label that touches nothing, one in a row that
  isn't a passive row, and one of a terminal that the row doesn't draw; and a
  strap (`vss.sd↓`) to a row of resistors' rail, which is their body's: rows
  strap to tap rows.
- What stands outside a row of resistors is ordered against its bound, its
  resistors' and its tap's conductors, on the row's own layers, above it and
  below it alike: its terminals' `m1` is near its top, where a tap row's rail
  stands for the whole row.
- A mirrored row's halves are mirror images, so a picture that declares
  `mirror_x` pairs the vias and columns at its terminals as any others. Its pins
  aren't paired: each is held in its terminal's metal, which is its mirror
  image's image.
- Explain lists a row of resistors' terminals among the rows' contacts, left to
  right, a resistor's two at its x, each with its net and the labels that take
  it (`chain terminal`, then `-2.10  R0.a (vin)  L3C13 R0.a`).

The pair of the same file stands a mirrored row of loads above a pair's row, its
upper terminals joined on `m1` to a via on the axis, `vdd`'s, and its lower ones
run out of the row to the outputs' columns. `:resistors_check_test_<pdk>` checks
both with DRC and LVS. The resistor-load preamplifier's loads are such a row
above its quad (`blocks/resistor_preamp/resistor_preamp_layout.py`): their upper
terminals joined to each other and to `vdd`'s straps at the cell's edges by one
`m2` run, which a width sizes, landing on each terminal by two vias, one each
side of its label, which an overlay joins over the label, as the divider's below
on gf180mcuD; their lower ones, each landed on by two vias too, run out to the
outputs' pins on two `m2` runs, one from each landing, on lines of their own;
and their rail landed at its ends and fed on `m2` to `vss`'s straps. The voltage
divider's units were such a row alone, in its pictures until its port to a stick
diagram (`blocks/voltage_divider/voltage_divider.stk`), a chain like the one
above but with its last unit upright, and its pins `m3`, which a parent's
`connect` joins, where it joins no `m1` run at a resistor's head: on sky130A,
the first unit's free terminal and the last unit's end run on `m1` out of the
row to straps beside it; on gf180mcuD, whose electromigration limits neither an
`m1` run from a head nor one cut meets, two vias land on each terminal, one each
side of its label, which an overlay joins over the label on `m2`, and at the
chain's ends a second overlay on `m3` (see
[Composing pictures](#composing-pictures)), and the chain runs on `m2`. Its
rail, landed at its end, is fed on `m2` to the ground's strap. A picture names
each resistor, so it draws one number of them: the divider has a picture of each
chain that its targets declare, on each PDK.

A row of a capacitor (`capacitors("CC", name="cc", contacts="left")`, see
[layout.md](layout.md#rows)) is a band too. Its labels are its capacitor's
terminals, `CC.a` over its top plates and `CC.b` over its bottom plate's cuts,
both on the metal above the bottom plate, `m4` on SKY130 and `m5` on GF180MCU.
The capacitor over a resistor of
`ledare/layout/routing/pictures/capacitor_cases.py`, in series as a Miller
compensation's are, on GF180MCU, where the terminals' runs are `m5` (`┄`, `┆`):

```text
            O                                     X
top         ↑                                     ↑
            ║@out                                 ║@x
cc          ║       [               CC.a    ]     ║
            •┄┄┄┄┄┄┄[┄CC.b             ┆    ]     ║
                                       ┆          ║
rz                          [      RZ.b•   ]      ║
                            [ RZ.a ────────]──────•
                            [─ @vss ───────]
```

`CC.a`'s run goes down out of the row to a via that lands on `RZ.b`, the
resistor being turned over and under the capacitor, and `CC.b`'s out of the row
to out's column.

- **A capacitor's terminals span its plate's height**, so their labels stand on
  any of its row's lines, and it has no rail: `expand` refuses one drawn on its
  lines.
- **Its bottom plate is under its terminals**, so a run on the terminals' metal
  reaches them: it starts at the terminal, as at a resistor's, and goes out of
  the row to a via beyond the plate. A via that touches a terminal's label lands
  from its metal up only: one that reaches below it, where its pad would stand
  on the plate, is refused ("the via that lands on CC.b goes up from its metal,
  m4, but m3 meets it, below, where the capacitor's bottom plate is"). No via
  lands on `CC.b`, whose metal over the plate's cuts is only as wide as their
  enclosure, narrower than any via's pad ("no via lands on CC.b: ... draw a
  run"), and on GF180MCU, whose `m5` is the top metal, none lands on `CC.a`
  either; on SKY130 one lands on `CC.a` from `m4` up to `m5`. As the metal
  differs, a picture that routes a capacitor is drawn for each PDK; the file's
  SKY130 pictures draw the same runs on `m4` (`┅`, `┇`).
- What stands outside the row is ordered against its bound, as against a row of
  resistors', and on the bottom plate's layer (`m3` on SKY130, `m4` on GF180MCU)
  the order keeps the plate's own space, 1.2 µm, the capacitor rules' from other
  metal, which the lowering's proof keeps from the plate whatever the metal's
  net: out's via beside it, on the plate's net, and the via on `RZ.b`, below it,
  keep that from it.
- Explain lists its terminals among the rows' contacts, as a row of resistors'
  (`cc terminal`, then `-3.53  CC.b (out)  L4C23 CC.b`).

The same file stands a capacitor between a PMOS row in its well and an NMOS row,
out's column joining the drains' tracks and the capacitor's terminal a beside
them; `:capacitors_check_test_<pdk>` checks both with DRC and LVS.

## Frames side by side

Frames of rows that stand side by side (`Layout.place_frames`, see
[layout.md](layout.md#frames-side-by-side)) are drawn in one picture, each
frame's rows in columns of their own, left to right as placed, and top to bottom
as placed within each. Several frames' rows may share a line. The two-stage
amplifier of `ledare/layout/routing/pictures/frame_cases.py`, its first stage,
its second and its compensation aligned at their tops, on gf180mcuD:

```text
                                        V       X   B                         W        O                       A
power, power2, cc   [──── @vdd ─────────────]─•━━━━━━━━━•─[───── vdd ─────────────]         [               CC.a          ]
                      x.sd↑ •━━━━━━━━━━━━━━━━━━━•             out.sd↑ •━━━━━━━━━━━━━━━━•┄┄┄┄[┄CC.b             ┆          ]
load, source        [ vdd.sd↑               ]   ║         [ vdd.sd↑               ]    ║                       ┆
                      bias.g↓ •━━━━━━━━━━━━━━━━━║━━━•                                  ║                       ┆
                   ←━━@inp━━━━━━• inp.g↑        ║   ║@bias                             ║                       ┆
input               [ vss.sd↓               ]   ║   •━━━━━━━━━• bias.g↓                ║@out                   ┆
                      x.sd↓ •━━━━━━━━━━━━━━━━━━━•                                      ║                       ┆
ground              [──── vss ──────────•───]   ║                                      ║                       ┆
                                        ║       •━━━━━━━━━━━━━━━━━━━• x.g↑             ║                       ┆
, driver                                ║       ║         [ vss.sd↓               ]    ║                       ┆
                                        ║       ║             out.sd↓ •━━━━━━━━━━━━━━━━•                       ┆
, ground2                               ║       ║         [──── vss ──────────•───]                            ┆
                                        ║       ║                             ║                                ┆
, , rz                                  ║       ║                             ║                     [      RZ.b•  ]
                                        ║       •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━║━━━━━━━━━━━━━━━━━•───[─RZ.a        ]
                                        •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━•─[─── @vss ────]
```

- **The margin holds a field per frame**, left to right, separated by commas,
  trailing empty fields left out. A field names the row that its frame starts on
  the line, whose brackets are the line's pair in its frame's columns (on the
  first rows' line, the pairs left to right); an empty field, a frame that
  starts no row there, whose row on the line above goes on in a pair at the same
  columns, or a channel line of that frame. So `power, power2, cc` starts a row
  in each frame, `, driver` one in the second only, and `, , rz` one in the
  third, while the first two frames' lines are channel lines. Where the first
  frame starts no row, its field may name the line, as a channel line is named,
  and a line's elements are named after its first field (see
  [How elements are named](#how-elements-are-named)). Its field names a row or
  the line by how many pairs the line draws for the rows that it starts outside
  other frames' rows' columns: one fewer, and the first field names the line.
  Where the first of those pairs stands left of every other frame's rows so far,
  and no frame between the first and the next that the margin names has rows, it
  could be either frame's, and `parse` refuses the line rather than let the
  count decide: draw each row's brackets, or leave the first field empty, and
  the line is named after the next row that it names.
- **A frame's columns are its span**, from its rows' leftmost bracket to their
  rightmost. The spans don't overlap and stand left to right. Rows of different
  frames on one line say nothing about their heights, which the frames'
  alignment and each frame's gaps set; but a run between landings on two frames'
  rails, whatever rows the frames align at, keeps each landing within its rail,
  and the lowering widens either frame's gaps until the run's line is within
  both. Where the landings' pads are as tall as the rails, as at a rail's least
  height, the rails so stand at one height (`frame_cases.py`'s LEVEL, which
  `frames_test` checks:
  `test_a_run_between_two_frames_rails_holds_them_at_one_height`).
- **Lines relate frames only through what crosses between them.** What stands in
  a gap between two spans, columns and runs, is ordered as anywhere else,
  against both frames' items that face it, and a run that crosses a frame's
  columns is ordered against that frame's items on its line and above and below
  it. What stands in two frames' columns faces nothing in common, so the
  expansion orders nothing between them, as the lines don't state the frames'
  heights; where the proof needs two such apart, a row's own objects among them,
  the lowering completes their order as any other's (see
  [What the expansion adds](#what-the-expansion-adds)).
- **A label names its own frame's rows**: on a channel line, `↓` the row above
  and `↑` the row below in the frame whose columns it stands in. `parse` refuses
  a bundle's label outside every frame's columns.
- **A rail is its own row's.** Its `─` are those on its line in its frame's
  columns (the first frame's reaching to the picture's left, the last frame's to
  its right), every one of them as in a picture of one frame, and in a gap
  between frames those that go on from its row's bracket, unbroken but by its
  landings and the columns across it. Another frame may draw `m1` on that line
  in its columns, and so may a gap that isn't beside the rail's frame. In a gap
  beside it, `parse` refuses `m1` on the rail's line but for a run that goes on
  from the bracket of a row on the line with no rail there: it would stand
  beside the rail, where a picture of one frame reads every `─` on the line as
  the rail. It refuses two rows' rails that meet, which stand at their own
  heights: join them on another layer, between landings, as `power` and `power2`
  are joined above.
- **The picture draws the frames placed**: as many, each one's rows in its
  columns, top to bottom as placed, which `expand` checks.
- **A symmetry declaration holds one frame**, which its `frame=` names (see
  [Symmetry](#symmetry)): `expand` refuses one without it, as symmetry across
  frames waits for a block that needs it
  ([proposals/done/composition.md](proposals/done/composition.md), decision 6).
- **The edit tools** read the margin's fields and edit the picture as any other;
  a move refuses a column, or a label that goes along, that would move from one
  frame's columns, or a gap between two, to another's (see
  [Reading and editing](#reading-and-editing)).

As between rows, the picture states no distances between frames: a gap that
`place_frames` states `auto` (normally) or `at_least(n)` the lowering widens to
the room that what the picture draws in it needs, in its one solve, which keeps
the frames' shapes apart by the rules at the heights that it gives them
([layout.md](layout.md#frames-side-by-side)). `:frames_check_test_<pdk>` checks
the file's cases with DRC and LVS, at the gaps that the lowering derives and at
gaps pinned: TOP, BOTTOM (aligned at the frames' bottoms, the resistor over the
capacitor), and WIDE, TOP's picture of a block whose resistor is wider than its
capacitor; and PAIRS, two pairs side by side, each mirrored about its own axis
(see [Symmetry](#symmetry)). The Miller OTA's pictures drew three frames on
gf180mcuD and two on sky130A, which its stick diagram
(`blocks/miller_ota/miller_ota.stk`) draws now, a frame per variant.

## Pins at the cell's edge

An arrow standing alone at a run's end, pointing away from the run, says that
the run goes on to the cell's edge on that side. Here `out`'s pin rises from its
collector's via to the cell's top edge:

```text
top       ↑@out
          ║
          •━━━━━ out.sd↑
```

- `↑` ends a vertical run at its top, on the picture's first line, and `↓` at
  its bottom, on its last line; `←` ends a horizontal run at its left, in the
  picture's leftmost column, and `→` at its right, in its rightmost. The columns
  are those of everything drawn (runs, vias, labels, rows' brackets, rails), not
  of names in the margin, the header or comments; in a stack or an overlay,
  those of the pictures together. Nothing is drawn beyond an arrow, so the
  picture's edge stands for the cell's.
- The arrow is its run's last cell, and the run takes its layer from its other
  cells: an arrow says no layer, so a run shows its layer in a cell of its own,
  as a run under a crossing glyph does.
- The lowering ends the run's metal where the cell's bounding box ends on that
  side: beyond everything else drawn before `draw`, wells included, or as far as
  the run's minimum area needs, where its via is the outermost shape. It keeps
  the other wires clear of all of it, by the orders that the picture states on
  the lines the run is drawn on. Draw everything else before `draw`: `finish`
  refuses a cell that something drawn later extends past the run.
- An arrow, like a symmetry declaration, makes the lowering place the whole
  picture by its wires' length; among the shortest routings, it then pulls each
  edge that an arrow reaches in as far as it goes. Without either, the lowering
  places each element as low and as far left as its orders allow. So the first
  arrow in a picture without a symmetry can move other nets' wires.
- A port on the run exports it as on any run, so its pin reaches the edge: a
  column with `↑` at its top reaches from its via to the top edge. A pin is
  still the one wire a port exports: a column from `↓` to `↑` through a via
  reaches over the cell's height, but as two wires, unless the port is marked
  `↕`, which exports the whole column (see [Whole columns](#whole-columns)).
- `draw` checks the picture against the schematic before lowering: a port that
  the schematic says a parent joins at an edge (`out("out", edge="top")`, see
  [layout.md](layout.md#pins-and-the-edges-a-parent-joins)) and that the picture
  exports needs an arrow to that edge at the end of its pin's wire, and `draw`
  says how to draw it otherwise. A block that draws such a port's pin itself
  doesn't export the port from its picture. An arrow on a port without an edge
  is allowed, but the schematic then promises a parent no edge, so explain notes
  a port whose pins reach one edge only
  (`L2C34  @vdd: port vdd, reaching only the cell's top edge, which the schematic doesn't declare: a parent that is to join it there needs edge="top"`);
  a strap from edge to edge, or a rail to the left and right, reaches two.
- An arrow's image under a symmetry declaration is an arrow to the mirrored
  edge: `↑` and `↓` swap under `mirror_y`, `←` and `→` under `mirror_x`, and
  both under `half_turn`. Explain notes each arrow
  (`L1C19  ↑: wire.A.top-top+3 reaches the cell's top edge, m3`).
- A label's arrow stands against its word. One a space apart is the label's too,
  but on the picture's first or last line, where a column's line meets it on the
  side it points away from, it could be either's, and `parse` refuses it: write
  the label's arrow against its word, or move the label.

`parse` refuses an arrow away from the picture's edge, pointing into its run,
ending a run of the other direction, in the middle of a run or at no run's end;
the edit tools refuse an edit that leaves one so.

- **Pins at stated places.** Where the block's parameters state where a port's
  pin stands along its edge (`layout.pins_at`, see
  [layout.md](layout.md#stated-pin-positions)), the lowering puts the arrow that
  ends the port's pin there: its x at the top or the bottom edge, its y at the
  left or the right. The pin's column must be free to stand there, joined to
  what it serves by a track whose length takes up the difference (the
  StrongARM's inputs in its picture, before its port to its stick diagram); a
  column on a contact's x can stand nowhere else, and the lowering is
  infeasible.
- **A cell that abuts its neighbours** (`layout.abut("bottom", ...)`, before
  `draw`, see [layout.md](layout.md#cells-that-abut-their-neighbours)) keeps
  every shape its margin (half its layer's spacing, or more for wide metal) from
  its edges, but for its pins and rails at them: where an arrow reaches such an
  edge, the lowering puts the edge that far beyond everything else. An arrow
  that is no port's pin meets nothing there, and `finish` refuses it.

### Rails to the cell's edges

An arrow on a tap row's rail's line, `←` at the picture's leftmost column or `→`
at its rightmost, against the rail or the row's bracket (through a landing at
the rail's end), takes the rail on to the cell's edge on that side, so that it
continues into the rail of a neighbour that abuts the cell there. The rail's
name written as a port exports the rail: its wires to the edges, each a pin of
the port, or with no arrow the rail itself.

```text
vss    ←[──────────║── @vss ─────║──────────]→
```

The lowering draws each as an m1 wire as tall as the rail and at its height,
from the rail's end to the edge, which continues the rail: what else lands on
the rail joins it there. Where landings stand beyond the row's bracket on that
side, the wire goes on from the last of them (see
[Landings on a rail](#landings-on-a-rail)), and a port's pin is the whole of the
rail's m1 beyond its end. In ASCII the arrows are `<` and `>`. The arrows are
the rail's last cells, which the edit tools keep at its ends. Explain notes each
(`L29C8  ←: rail.vss.left takes vss's rail (vss) on to the cell's left edge, m1`),
and the symmetry check pairs a left one with a right one under `mirror_x`.

### Landings on a rail

A via beside a tap row's rail, on its line, lands on the rail: a via from `m1`
to the via's top layer, once, wherever the rail is drawn beside it.

- **Within the row's brackets** it lands on the native rail, anywhere along it,
  between the row's straps to the rail (`vss.sd↓`) or over one. The lowering
  keeps the via's `m1` pad within the rail, so the pad is the rail's metal
  wherever the via stands, and the landing isn't ordered against the straps,
  whose contacts the picture doesn't place. Drawn at the rail's end, the rail on
  one side of it only (`─•]`), it stands beyond the straps on that side.
- **Beyond the row's brackets**, the rail drawn there takes the rail's `m1` on
  from its end, as tall as the rail and at its height, to each landing in turn,
  and on to the cell's edge if an arrow ends it. That `m1` covers the landing's
  pad, so it needs no order against the straps either, nor against its own tap
  row, which it joins. The rows engine's rails reached columns beyond the rows
  so; before, a picture landed such columns at the rails' ends and fed them on
  `m2`.

Where along the rail a landing stands follows from its column's other orders, as
for any column.

A tap row's brackets say where its native rail ends. The rail spans the
transistor rows' diffusion, so a column a pitch from the outermost contacts'
columns may stand beyond it on one PDK and within it on another. Drawn beyond
the bracket, its landing may stand within the rail's end too, but by half the
rail's height, less a grid step, at most: the `m1` taken on starts from a point
half the rail's height within its end, and goes on from there at least a grid
step. A column that must stand further within on one PDK and beyond the rail's
end on another can be drawn neither way: within the brackets, the rail's window
keeps its landing on the rail, and beyond them, the lowering finds the
constraints contradictory. The inverter's picture, before the block drew from
its stick diagram (`blocks/inverter/inverter.stk`), landed its supplies' straps
beyond the brackets, `vdd`'s beyond the left end of its tap and `vss`'s beyond
the right end of its own, each tap's rail going on to both edges; on gf180mcuD,
`vdd`'s stood within its rail's end, at that limit:

```text
                A     V            Y         W
top             ↑     ↑            ↑         ↑
                ║@a   ║@vdd↕       ║@y  @vss↕║
vdd          ←──║─────•─[─ vdd ────║─────────║─]→
pmos          [ ║     ║ vdd.sd↑    ║         ║ ]  # MP
   ...
nmos          [       ║  a.g       ║         ║ ]  # MN
              [       ║      y.sd↓ •         ║ ]
              [       ║ vss.sd↓              ║ ]
vss          ←[───────║── vss ─────────────]─•──→
                      ║                      ║
bottom                ↓                      ↓
```

`expand` refuses a rail drawn beyond a bracket that is broken there, that goes
on past its last landing to no arrow, or that reaches neither a landing nor an
arrow, and a landing of `m1` alone, which joins nothing to the rail, naming the
cell. `ledare/layout/routing/pictures/landing_cases.py` draws the preamplifier's
tail and bias row with `vss`'s pins landing between its sources' straps, a
landing over a strap's foot and one within `m1`'s spacing of a strap, and pins
beyond the row, which `:landings_check_test_<pdk>` checks with DRC and LVS.

### Whole columns

A port marked `↕` against its word (ASCII `:`), on a column, exports the whole
column as one pin: the column's layer, straight up and down from the port
through the vias and joints on it, to where it ends either way, at an arrow, a
via or a contact, a bend, or `◦`. A column from an arrow at the picture's top
edge to one at its bottom is a strap that spans the cell, which a parent's power
grid can land on at any height:

```text
                   S
top                ↑
                   ║@vss↕
         vss.sd↓ ━━•━━ vss.sd↓
ground   [──── vss ─•──────]
                   ║
bot                ↓
```

A column from a contact to one edge is a pin from where the column starts to
that edge, and a column that reaches no edge is a pin too. So two stages side by
side join on one `m4` wire of `Layout.connect`: the first's output, y, rises
from its NMOS's drain, below the gates, through the PMOS's drain to the top
edge, and the second's input, a, from the bottom edge to its gates, so that the
two overlap between the first's NMOS drain and the second's gates
(`ledare/layout/inverter_case.py`, `STAGE`):

```text
                A     V            Y         W
top                   ↑            ↑         ↑
                      ║@vdd↕       ║@y↕ @vss↕║
vdd                   •─[─ vdd ────║─────────║─]
pmos          [       ║ vdd.sd↑    ║         ║ ]  # MP
              [       ║      y.sd↓ •         ║ ]
              [       ║  a.g       ║         ║ ]
                      ║   │        ║         ║
                •━━━━━║━━━•        ║         ║
                ║     ║   │        ║         ║
nmos          [ ║     ║  a.g       ║         ║ ]  # MN
              [ ║     ║      y.sd↓ •         ║ ]
              [ ║     ║ vss.sd↓              ║ ]
vss           [─║─────║── vss ─────────────]─•
                ║@a   ║                      ║
bottom          ↓     ↓                      ↓
```

Unmarked, the port exports the one wire that it is on, from the top edge to the
PMOS's drain, which ends above the second stage's gates. The pin is the column's
wire as the lowering draws it, from the end of its lowest wire to the end of its
highest: at an arrow, the cell's edge; at a via, the wire's end over it, which
the via's pad may reach past. Explain notes each such port with what its column
ends at
(`@y: port y, exporting the whole column through wire.Y.top-pmos+1, from nmos.y.sd.access.via to the cell's top edge`).
`expand` refuses the mark where the port is on no column: on a track, on a
rail's name, or after an annotation's label, and
`ledare/layout/routing/pictures/supplies_test.py` tests the mark on a specimen.

## Ends at nothing

A hollow dot, `◦` (ASCII `.`), as a run's last cell says that the run ends there
at nothing, on purpose: `━━━◦` ends going right, `◦━━━` going left, and a column
ends at a dot below or above it. One dot serves every layer and way: the one run
it touches says which. Such an end exists for a symmetry: a net runs on another
net's track as far as that net's image would, so that each side's column meets
the tracks its mirror image's does. The crossing on four tracks
(decisions/routing.md, "Nets that cross the axis cross on four `m2` tracks,
...") has four: here `outp` rises from G to the second track just left of the
axis and crosses it to P, `outn` does the same turned half a turn from H, and
each runs on the other's tracks from its own columns towards the axis:

```text
          G     N           T           P     H
high      •━━━━━║━━━━━━━━◦  ║  ┏━━━━━━━━║━━━━━•
          ║     ║           ║  ┃        ║     ║
          ║     •━━━━━━━━━━━║━━┛  ◦━━━━━•     ║
          ║     ║           ║           ║     ║
          ║     •━━━━━◦  ┏━━║━━━━━━━━━━━•     ║
          ║     ║        ┃  ║           ║     ║
low       •━━━━━║━━━━━━━━┛  ║  ◦━━━━━━━━║━━━━━•
```

```python
mirror_x(outp="outn", G="H", N="P")
half_turn(outp="outn", G="H", N="P", center="T", within=("high", "low"))
```

- An end must have an image under one of the picture's symmetry declarations: a
  via, a bend or another end of the renamed net at its mirrored position.
  `expand` refuses one that no declaration pairs, saying what each declaration
  found there
  (`◦: a run ending at nothing needs a mirror image under a symmetry declaration, ... (mirror_x 0: end.N+6.high+4 has no image)`,
  without the half turn). A free end has no position of its own: the lowering
  would shorten it to its column.
- The image holds it. Under `mirror_x` above, `outn`'s stub on the lowest track
  ends at the image of `outp`'s step, and `outp`'s on the highest at `outn`'s;
  the half turn pairs the two middle tracks' stubs with each other, and each
  step with the other's.
- The lowering draws each end as near its image as the orders let it, and
  doesn't shorten its run for its own sake. For an image across the axis, that
  is as near the axis as the order between the end and what faces it allows: the
  steps come a spacing apart, either side of the axis, and the middle tracks'
  stubs end a spacing short of the other net's step, as the rows engine drew
  them (`framework_tests`'s `strongarm_picture_test` checks the gaps from the
  rules on both PDKs). Without that, the wire-length objective would shorten the
  outer stubs by moving their images, the steps, away from the axis: past the
  trunks, to the gates' columns.
- So an image holds an end only where its declaration reflects the end's run,
  `mirror_x` or a half turn a track's and `mirror_y` or a half turn a column's,
  and lies ahead of the end, the way its run goes out. A declaration that keeps
  the run's direction (`mirror_x` for columns) would leave the end's length to
  the lowering's tie-break, and an image behind the end would draw it back
  towards its run's other end: `expand` refuses an end that no image holds, and
  one that an image behind it would draw back, saying which.
- The end pairs with its image whatever that is drawn as. An end and a bend are
  drawn unlike each other, and the symmetry check reports them unless another
  declaration matches them, as the half turn matches the steps and the outer
  tracks' ends above.
- The end is the last cell of the one run it touches, apart from what would end
  the run otherwise: `parse` refuses one that touches no run, the ends of two
  runs, a via, a bend or a label, one in the middle of a run or crossed by
  another run, and one ending a run whose other end isn't a via or a bend. Like
  an arrow, it names no layer, so its run shows its layer in a cell of its own.
- Explain notes each end and its images
  (`L8C32 ◦ end.T+3.low: wire.low.T+3-H ends at nothing, held at the image of bend.N+9.low (L8C26) under mirror_x 0, and at the image of end.N+9.high (L2C26) under half_turn 1`).
- The edit tools keep each end, its place and its way, as they keep an arrow: a
  line inserted before an end doesn't grow its column past it, a moved column
  takes its ends with it, and a run that stretches to a moved via keeps the end
  at its other end.

## Composing pictures

- `stack(*texts)` puts pictures one above the other as one, for example a
  block's two stages. Their header names must agree: a column has one name and
  one position.

- `overlay(base, top)` draws `top` over `base`'s lines: another layer in the
  same place. `top`'s named lines are `base`'s lines of that name, and its other
  lines follow on. Its header names stand where `base` has them. A via of `top`
  on a via of `base` stacks on it; on a run of `base` it joins the run there,
  unless that would touch a via of the run. A via of `top` on a rail, or beside
  one, lands on it, as a via of `base` there does. A run of `top` over a via or
  a run of `base` doesn't connect to it, as anywhere else. A bend can't sit on
  metal below, a rail included, nor beside a rail, where it would land. An
  overlay may redraw a column of `base` to show where its vias land; the redrawn
  run is the same conductor, if it is drawn in the same layer.

- **Overlays over overlays.** `overlay(overlay(base, first), second)` draws
  `second` over `base` and `first` together, on `base`'s lines, as `first` is
  drawn over `base`: where runs of more than one layer stand over the same
  cells, which one picture can't draw, as a cell holds one glyph, all but one of
  them are drawn in overlays, one over another. `second` meets `base` and
  `first` as an overlay meets the picture below it: its vias stack on their vias
  or join their runs, its runs pass over what they don't join, and a run of its
  that retraces one of theirs in its layer is the same conductor. A block's
  picture test composes them in the same order (see
  [Reading and editing](#reading-and-editing)).

- **A run over what it doesn't join.** A cell holds one glyph, so where a run
  passes over a via, a run or a label without joining it, as another net's
  column passes over a via in its contact's lane, draw the run that passes over
  in an overlay, and the rest below it, where it is. It passes over metal of
  other layers only: `expand` refuses an overlay's run over a via with a pad on
  the run's layer, or over a run, a bend or a rail of its layer, the rail's name
  included, or, on `m1`, over a label, whose contacts and their straps are `m1`,
  which it would short. Explain lists each place that the overlay covers. Two
  vias never touch across an overlay either: `overlay` refuses its via a line or
  a column from a via below, and `expand` one that stands on no metal below and
  has one layer, which joins nothing, as where the picture below was edited and
  the overlay wasn't. The StrongARM's tail column passes over the clock's via to
  the tail's gate, the via's `m1` stub and the gate's label, all on the axis
  (here the columns near T):

  ```text
                                T
  jog     ━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━
  pair
          ━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━

  clock   ━━━━━━━━━━━━━━━━━━━━━━•━━━━━━━━━━━━━━━━━━━━━━
                                │
  tail         [              clk.g              ]
               [  tail.sd↓ ━━━━━•━━━━━ tail.sd↓  ]
  ```

  ```text
                                T
  pair
                                •
                                ║
                                ║
                                ║
                                ║
                                •
  ```

  The second picture, `TAIL`, is drawn with
  `overlay(parse(ROUTING), parse(TAIL))` (the StrongARM's picture, before its
  port): its `pair` is the pair row's first line, and its other lines follow on.
  Without it the via would stand beside the column, where the lowering doesn't
  keep it (see [One picture on several PDKs](#one-picture-on-several-pdks)).

- An overlay's column that rises from a via of a collector below is the
  collector's spine, as a column drawn below would be: `TAIL`'s, from the pair's
  and the tail's `tail.sd` collectors. On an access's via, the access rises to
  the overlay's layer.

- An overlay's line may name a line of `base` or a row, meaning the row's first
  line, and a line and a row can't share a name. Of labels, an overlay draws
  ports only. A port of the overlay touches a run of the overlay, directly (no
  space between), or stands beside a column of either picture; it ignores
  `base`'s runs under it, and follows none of `base`'s annotations. `base`'s
  labels, in turn, ignore the overlay's runs and vias. So an overlay may stand
  over `base`'s labels: the double tail's m4 feedback crossing passed over the
  latch's gate accesses' labels, before the block's port to its stick diagram.

- Explain and the ruler show the two together. Each line of an overlay that
  draws something stands under the line of `base` that it draws on, column for
  column, marked by the overlay's highest layer where a line's number stands;
  the header names that it adds stand under the header. `base`'s lines keep
  their numbers, which the notes and the parser's messages count; an overlay's
  elements are at `base`'s lines. Several overlays' lines follow one another in
  the order composed, and a stack shows as the one picture it is, numbered
  through. The double tail's crossing, before its port:

  ```
  10  low         ║  ║                  outn.g↑ •━━•                     •━━• outp.g↑                  ║  ║
  m4  low            •┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┻┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•   ◦┅┻┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅┅•
  11              ║  ║@ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• fn.g↑   fp.g↑ •━━━━━━━━━━━━━━━━━━━━━━━━━━━━━• @║  ║
  ```

  Explain then lists where an overlay covers `base`'s text or metal without
  connecting, cells one after another along a line, or down a column, as one
  place:

  ```
  Where an overlay covers the picture below:
    ...
    L10C35–41  an m4 run, an m4 bend and an m4 run pass over outn.g↑, without connecting
    L10C43–46  an m4 run passes over a via, an m2 run and a via, without connecting
    L10C73–79  an m4 run, an m4 bend and an m4 run pass over outp.g↑, without connecting
  ```

  A via stacked on one below, a via on a run below, a via on a rail or beside
  one, which lands on it, and a run that retraces one connect, and aren't
  listed.

- A column of an overlay must stand on lines of `base` that follow on, as its
  own lines do: `overlay` refuses one whose lines the naming spreads apart or
  folds together.

- `overlay`'s refusals give the overlay's positions in its own lines, which the
  composed view leaves unnumbered and `ruler FILE TOP` numbers (see
  [Reading and editing](#reading-and-editing)); a line below is named as one.

- `parse(text, horizontal="m2", vertical="m3")` sets the layers of ASCII runs
  that carry no layer digit.

## Symmetry

`expand(..., symmetry=[...])` takes declarations of the picture's symmetry and
checks the picture against them:

```python
mirror_x(x="out", inp="inn", X="O")   # left-right, renaming nets and columns
mirror_y(r2="r3", within=("r3", "r2"))  # top-bottom, renaming rows
half_turn(outa="outb", center="P", within=("r3", "r2"),
          about=("r3.outa.sd", "r2.outb.sd"))
```

- Each declaration renames nets, column names and row names in pairs, as
  keywords, or in a mapping for names that aren't identifiers:
  `mirror_x({"M1.d": "M10.d"}, inp="inn")`. The axis is midway between renamed
  columns or rows, or on the column `center` names. The check maps each element
  to its mirrored position in the text, about that axis, and compares it with
  what's drawn there, nets renamed: column names only locate the axis.
- `within=(first, last)` limits it to the lines from one row or named line to
  another.
- `frame="core"`, on a picture of frames side by side (see
  [Frames side by side](#frames-side-by-side)), confines it to that frame's
  columns, from the column after the span of the frame before it to the one
  before the next frame's span, so that the other frames' elements aren't
  reported as having no image, and takes its centre from that frame's rows; a
  gap's columns are both neighbours', and what stands in them, having no image,
  is reported. A declaration on a picture of frames names its frame, and one on
  a picture of one frame names none; the columns and rows that it names, in its
  pairs, `within`, `center` and `about`, are its frame's, and `expand` refuses
  another frame's by name. Each frame is mirrored about its own axis, which
  moves across with the frame; frame_cases.py's PAIRS declares one for each of
  two pairs side by side.
- `about=("r3.outa.sd", "r2.outb.sd")` names two bundles, each by its row and
  then its label as drawn; the correspondence is centred on the midpoint of
  their first contacts. `center` places the picture's axis, for pairing what is
  drawn; `about` places the geometric centre that the lowering keeps.
- A declaration that turns top to bottom (`mirror_y`, `half_turn`) takes its
  centre across the picture's lines from `about`'s contacts, or from those of
  its renamed nets, unless its lines are channel lines only, no row's line among
  them (the half turn of a crossing, in [Ends at nothing](#ends-at-nothing)),
  which no contacts are centred on: that one keeps its centre across them
  wherever its pairs put it, the same for all of them, and `about` places only
  its centre across the columns.

Each point whose image is drawn alike becomes a geometric correspondence for the
lowering, and a point that is its own image, on the axis (at the centre, for a
half turn), is held there, but for an end at nothing, which only another image
holds. Where the contacts keep such a point off the axis across x, `draw`'s
conflict notes where the axis stands, midway between the declaration's two
contacts, and the contact or the gap between two that the picture draws the
point at, with their x. `Expansion.asymmetric` lists every element that no
declaration matches, by its name, and why: no image, a different net, drawn
unlike its image (a via against a bend, other arms, other layers, an arrow to
another edge, an end at nothing against a via or a bend), or a port without an
image, named by the wire it exports (by its cell where two ports of one text
export one wire). Only ports on nets a declaration renames are compared. A
block's picture test in `framework_tests` pins that list, so a new asymmetry is
a test failure; explain gives each entry's position.

An element that one declaration matches isn't listed, even where another loses
it: a point may lose its image under one declaration and keep it under another,
and its correspondence under the first drops out unreported. So explain gives
each declaration's number of pairs too, and of the points that it holds on its
axis (see below).

A gap that the lowering derives (`auto`, `at_least`) moves the rows above it
against those below, and with them the centroids of a matched group's members
(common centroid, dispersion) that stand in several rows, apart where the
members have unequal shares of their places below it. A `mirror_y` or
`half_turn` that pairs points keeps the gaps that it derives within its lines
each other's images, which move the members back as much, where each has as many
places in a row as in its image: `draw` places each such gap as wide as the
widest of its images before it lowers, and the room that it widens by holds them
equal, as alone it may be one side's; a pinned one holds its images as wide as
it is placed, and `draw` refuses images that can't stand so
(`image_gaps_test.py`). `draw` refuses a group whose centroids the gaps it
derives could move apart, and names those gaps: state them, or place the rows so
and declare their symmetry over all of them, as the mirror bank's picture did.

## Techniques

`expand(..., techniques=[...])` takes statements of the techniques that the
picture draws, written beside its symmetry declarations, and checks the picture
against them; `draw` states them on its snapshot of the layout
(`Snapshot.state`), refused as `Layout.state` refuses them, and of the layout
with the lowering that draws, so that a draw that fails states none of them; the
layout's `finish` checks the drawn cell against them, whoever drew it: shields,
rows kept clear and spacings, as the rows engine's `Stack.shield`,
`group(columns="clear")` and `Stack.spacing` were, a width that wires of nets
are drawn, and the same metal over a matched group's gates:

```python
shield("ibias", by="vss")                  # ibias's columns flanked by vss's, landed on its rails
clear("pair")                              # no other net's metal within the pair's brackets
spacing("clk", ("outp", "outn"), times=2)  # clk's metal twice the least spacing from the outputs'
width(("vdd", "vvdd"), 1500)               # vdd's and vvdd's wires from m2 up 1.5 um wide
width("out", 900, layers=("m2", "m3"))     # out's wires on m2 and m3 0.9 um wide
same_metal("MB1", "MB2", coverage="none")  # no metal over their gates
same_metal("MB3", "M0", coverage="equal")  # the same share of each one's gates under each metal
single_cuts(("inn", "inp"), why="...")     # inn's and inp's connections one cut, for a reason
least_widths("clk", layers="m3", why="...") # clk's m3 at its least width
no_end_pads("clk", layers="m3", why="...")  # no end pads at clk's m3 cuts
no_notch_fill("clk", layers="m3", why="...")  # none that needs a fill
least_enclosures("clk", layers="m1", why="...")  # least m1 at cuts
least_end_caps(("inp", "inn"), why="...")  # least gate end caps
least_spaces("clk", layers="m3", why="...")  # clk's pairs at the least
```

G13 normally widens least-width metal, adds route-end pads at cuts, grows a
cut's metal past its least enclosure and lengthens gates' end caps where the
completed cell has room, filling the notch that a pad would leave beside more of
its net ([layout.md](layout.md#g13-wider-lines-and-end-pads)). These statements
keep the named nets or layers at their least drawing for a circuit reason; an
empty scope means the whole cell. Two of one kind may not cover the same line,
and a paired net's covers its mirror image too. They appear as accepted findings
in Guidelines, with their reasons. The picture's geometry and connections stay
the same, including on PDKs without G13's descriptor figure.

- **`shield(net, by=...)`.** `net`'s columns are its vertical runs on `m3` and
  above: `m1`'s are a contact's stubs and straps, and `m2`'s steps between
  tracks. (The rows engine's columns were all on `m3`, which it shielded.) Along
  each line of each column, from the via or bend at its top to the one at its
  bottom:

  - the nearest metal of the column's layer on either side that isn't `net`'s is
    `by`'s: a column of `by` beside it on both sides, over its lines. `net`'s
    own metal is passed over, and so is a run of another layer that crosses
    both, a track;
  - no column of another net than `net` and `by` on a neighbouring layer (`m2`
    or `m4` beside an `m3` column) stands over it or between it and that shield.
    A picture may draw any layer there, so a shield of the column's layer alone
    would let an aggressor one layer up stand right over it;
  - the conductor of `by` found so lands on one of `by`'s rails or is `by`'s
    port. It lands through what the picture's runs, vias, labels and annotations
    join: a via beside the rail (a landing), or a collector or an access whose
    contacts the row straps to the rail (`vss.sd↑`). A port counts, on a run or
    after an annotation (`vss.sd↑ @vss`).

  `by` is a supply or ground port of the schematic, which `draw` checks, even
  while explaining. Unlike the rows engine's `Stack.shield`, which shielded the
  net's mirror image too, a picture's names one net: state its image's too. A
  shield column that the picture draws without an image is the symmetry check's
  report; an image net whose shield isn't stated, nothing reports.

- **`clear(*rows)`.** Rows next to each other, among them a row of transistors.
  No metal of a net that isn't theirs (their devices' terminals and bulks, and
  their taps' nets) is drawn within their brackets: no run of either direction,
  on any layer, no via and no bend, on the rows' lines and the lines between
  them, between the outermost brackets of their transistor rows. The rows engine
  drew only its `m3` columns over a group's rows, and a picture may draw any
  layer there, so `clear` covers every layer.

  A precise group's **no unrelated conductors** rule allows at most 1 % of *each
  member's* gate area under other nets' metal, on all conductors together (`li`,
  the metals and capacitor top plates). A column centred on a source/drain
  contact can cover the gates beside it even when it lands only on the contact.
  For native rows at the least contact-to-gate spacing, the pinned PDK
  descriptors give:

  | PDK | Least `m3` width | Contact width | Contact edge to gate | Contact centre to gate | A centred `m3` column's gate overlap |
  | -- | -- | -- | -- | -- | -- |
  | sky130A | 300 nm | 170 nm | 55 nm | 140 nm | 10 nm into each adjacent gate |
  | gf180mcuD | 280 nm | 220 nm | 150 nm | 260 nm | None; 120 nm from either gate |

  The overlap is
  `max(0, column_width / 2 - (contact_width / 2 + contact_to_gate))`. For a
  column crossing the full finger width, each covered gate edge contributes
  `overlap / (member_finger_count × gate_length)` of the member's gate area. For
  example, one SKY130 column between two gates of a 16-finger member with 150 nm
  gates covers `2 × 10 / (16 × 150) = 0.83 %` of its gate area. Crossing another
  row at two more edges covers 1.67 % in total, over the precise limit. Count
  only edges of the member for which the column's net is unrelated; overlapping
  metal counts once. Wider columns or via pads can cover more; a column over a
  gate rather than a contact can fail on either PDK.

  Keep unrelated columns beside a precise pair's brackets when that budget is
  tight, as the
  [resistor-load preamplifier](../blocks/resistor_preamp/README.md#layout) does
  with its inputs and outputs. `clear` permits the rows' combined terminal nets,
  whereas the matching rule permits each member's own terminals and bulk:
  another member's gate or drain can be unrelated even if `clear` accepts it.
  Check the drawn result with `:<block>_<pdk>_matching`; its report names the
  nets and the percentage over each member's gates. The
  [descriptor files](../ledare/pdk) supply the widths and contact spacings, and
  [matching.py](../ledare/signoff/matching/matching.py) measures the union of
  the covered gate area.

- **`spacing(a, b, times=k)`.** Two disjoint sets of nets, each a net or a tuple
  of nets, and a whole number `k` of at least 2. On each metal from `m2` up,
  every shape of a net of one set stays at least `k` times that layer's least
  spacing from every shape of a net of the other, edge to edge, along x or along
  y: what digital routers' non-default rules call double spacing at `times=2`.
  The factor means the same on every PDK and layer, and each PDK's rules give
  the distance: at `times=2`, 0.56 µm on gf180mcuD's `m2` and `m3`, and 0.28 and
  0.6 µm on sky130A's. It covers every routed shape, tracks as well as columns,
  as a picture draws either direction on any layer, but not the rows' own metal,
  `m1` and below, which the lowering can't move. It keeps shapes on one layer
  apart only: a track crossing a column is a crossing, and another net's run
  over a column on a neighbouring metal is what `shield` refuses. It names what
  it keeps apart, as `shield` does, and not its images too: where the symmetry
  declarations don't map a set onto itself, the correspondences carry the
  distance across the axis, but `finish` checks only what is stated.

  The picture has no distances, so `expand` checks only that both sets are drawn
  on one layer from `m2` up, and refuses a set drawn there not at all, or two
  drawn on no layer alike, which it would keep nothing apart on. The lowering
  keeps the distance: the expansion puts the statement into the routing IR (the
  graph's `Spacing`, see
  [lowering.md](lowering.md#orders-withins-and-correspondences)), so that every
  order between an item of one set and an item of the other keeps it where they
  face on a layer, and the separation proof asks it of every pair of their
  shapes on a layer; for two that no order relates, the lowering completes an
  order, which keeps it too. Where it doesn't fit, the conflict's order lines
  name it (see
  [When constraints contradict](lowering.md#when-constraints-contradict)), as
  for `ina` kept 20 times the spacing from `vss` in the picture of
  `pictures/statements_test.py`:

  > order.wire.high+3.S-T.pair.ina.gate.access.via: wire.high+3.S-T (L6C18)
  > below pair.ina.gate.access.via (L5C25) on m2, 5.6 um apart on m2 by
  > spacing("ina", "vss", times=20): pair.ina.gate.access.via.y >=
  > via.S.high+3.y + 5.88 um

  `draw` refuses a net that isn't the schematic's, and a spacing of a net from
  its own shield, which stands within room for another wire of it, so that a
  spacing of the two contradicts the shield once it asks for that room and short
  of it only narrows it. `expand` judges a set's metal from the picture alone:
  it refuses a net whose metal from `m2` up is only in a block placed before the
  picture is drawn, which a spacing in the routing IR (the graph's `Spacing`)
  can keep apart instead. The StrongARM's picture states
  `spacing("clk", "tail", times=3)` on gf180mcuD, which stands the clock's
  columns over the input pair's drains rather than its gates.

- **`single_cuts(nets, why=...)`.** A net or a tuple of nets whose connections
  keep one cut where the lowering and the rows' gate heads would draw two, and
  why, which the sign-off table names: the trade-off made in the open where
  space or a spec forbids the second cut. The lowering doesn't make room for a
  second cut on those nets, the rows' heads on them hold one, and the redundant
  cuts' check takes their single cuts as shortfalls that the block accepts
  (lowering.md, "Single cuts"). The picture has no cuts to check, so `expand`
  checks only that a net's image under a symmetry declaration keeps single cuts
  too, so that the images stay alike, naming the statement that would hold. It
  states nets whole; the vias that keep one cut alone, by their names, a block's
  parameters state (`at`, lowering.md, "Single cuts").

- **`width(nets, nm)`.** A net or a tuple of nets, and a width in nm, which a
  block takes from its parameters, as it is a size of each PDK: every routed
  wire of those nets on each metal from `m2` up, tracks and columns alike, is
  drawn exactly `nm` wide rather than at its layer's least width, for a path
  that carries current, whose drop or electromigration its least width would
  make a design error. `m1` runs are a contact's stubs and straps, in its lane,
  whose width the rows' contacts set, and keep their least. The lowering draws
  it: the expansion puts it into the routing IR (the graph's `Width`, see
  [lowering.md](lowering.md#wire-widths)), which sizes the nets' segments, and
  where two of them meet at a via, the via's cuts between their layers are an
  array that fills the narrowest of them (a 4 x 4 array or more keeps GF180MCU's
  larger space between its cuts, V\*.2b). At every other via the lowering makes
  room for a second cut, keeping one only where it finds none, and draws as many
  as fit where its shapes hold more (lowering.md, "Single cuts"). Orders and the
  separation proof keep the wide metal's spacing from a wire at least the
  layer's wide width (3.005 um on sky130A, 10.005 um on gf180mcuD). The picture
  has no widths, so `expand` checks only that each net is drawn from `m2` up,
  and that a net's image under a symmetry declaration, drawn there too, is
  stated as wide, so that the images stay alike; it names the statement that
  would hold (`width(("q", "qb"), 600)`). Where the wider wires need more room
  between the rows, the lowering places them again as far apart as they need, at
  gaps that are `auto` or `at_least`; where a gap is pinned, or no gaps would
  do, its constraints contradict, and their conflict says what the widths make
  of each item, a wire's width, a via's arrays' pads, and a rail's height
  (`native.mid.rail 0.38 um tall`, see [lowering.md](lowering.md#wire-widths));
  free the gap, or change the rail or the width. The lowering refuses a width
  under a layer's least where it sizes a segment there, an odd number of grid
  steps, as a wire is centred on its points, a net sized by two statements, and
  a statement that sizes no segment. A rail's width is native placement's
  (`place_rows(..., rail_widths=...)`, see [layout.md](layout.md#rows)), as a
  picture doesn't draw the rail. The power switch's picture stated
  `width(("vdd", "vvdd"), ...)` before its port to its stick diagram
  (blocks/power_switch).

  `layers=` names the metals that it sizes, a metal or a collection of them,
  each from `m2` up; the nets' wires on the others keep their least, and
  omitted, it sizes every metal from `m2` up, as above. It is for a net with a
  wire that must stay narrow on one layer where the rest carries current, as the
  Miller OTA's `out` on gf180mcuD needs: 0.9 µm wide on `m2` and `m3`, its strap
  and the second stage's drain tracks, but its run onto the capacitor's
  bottom-plate terminal is `m5` within the plate's 0.44 µm window, where no
  wider wire fits (its stick diagram's
  `width(["out"], ..., layers = ["m2", "m3"])`,
  `blocks/miller_ota/miller_ota.stk`, as its picture stated it). On a layer that
  it leaves out the net's metal stays narrow, a via's pad included: a via where
  a wire of a sized layer meets one of a layer that it leaves out keeps one cut
  between them, as at a wire of its layer's least width, and so does a via
  through a layer that it leaves out where only the via's pad is, which stays
  one cut's on that layer and between it and its neighbours, as the stacked via
  of a column on `m4` over a track on `m2`, its `m3` the pad alone, is under
  `layers=("m2", "m4")`. A metal that it names may hold a net's vias' pads
  alone, as a landing's on `m2` below a column on `m3`: such a pad is sized as
  the array that the sized wires meeting it hold, as without `layers=`, and one
  that no sized wire meets stays one cut's. So a column that carries nothing, as
  one that joins a tap row, can stand on a metal that the width leaves out, at
  its least, above the net's sized wires, while a sized column of the net lands
  on a rail through arrays. `width_cases.py`'s LAYERS sizes `m3` alone, out's
  column wide over its track on `m2` at its least and vss's landing one cut at
  each level; STACKED sizes `m4` alone over pads on `m2` and `m3`; PADS sizes
  `m2` and `m3`, where vss's only `m2` is its landing's pad, and draws ARRAYS'
  cell; and STACKED_PADS sizes out's on them under its column on `m4`, which
  keeps its least; `:widths_check_test_<pdk>` checks them all with DRC and LVS.

  `expand` refuses a layer that isn't a metal that a picture draws from `m2` up
  and an image stated on other layers. The layout and the lowering refuse,
  naming the statement, its nets and the layer, `m1`, whose wires are the
  contacts' stubs and straps and whose rails are `rail_widths`', a cut, and a
  layer that isn't one of the PDK's metals; and `finish`, not `expand`, refuses
  a named layer on which a net has no metal in the whole cell, neither a wire
  nor a via's pad (`out has no metal on m4 to size`), and a net with no wire on
  any named layer, whose pads there no sized wire meets, which the width sizes
  nothing of (`vss has no wire on m2, m3 to size`), as another lowering may draw
  the net there and the picture doesn't show a via's pads. An empty collection,
  which would read as the default, is refused, as is what isn't a layer's name.
  The statement names no position in the picture, so the edit tools' edits leave
  what it sizes as it was.

- **`same_metal(*members, coverage=...)`.** The members of one of the
  schematic's matched groups, in any order, which asks for the same metal
  (`EqualMetalCoverage`, the moderate and the precise presets'), and how it
  holds, on any conductor that the matching test's same metal reads (`li`, the
  metals and a MIM capacitor's top plate), of any net, the members' own
  included: `coverage="none"`, no metal over any member's gate, so that each
  member has 0 % on every layer, which the same metal passes, and no unrelated
  conductors and no MIM above too; or `coverage="equal"`, where metal must cross
  the members' rows, each member's share of its gate area under each conductor
  within 1 % of the others', as the same metal asks. The layout refuses another
  set of devices, a member that isn't a MOSFET, and a group that doesn't ask for
  it, as the technique serves that intent.

  The picture shows no gate, nor where along a row a column crosses it, so
  `expand` checks only that each member is in one of its rows of transistors,
  and explain lists what it draws within those rows' brackets. The lowering
  holds it: the expansion puts it into the routing IR (the graph's `SameMetal`,
  see [lowering.md](lowering.md#orders-withins-and-correspondences)), and each
  shape that the lowering draws on such a conductor stands off the members'
  gates, where the solve chooses, as it chooses a coordinate: a column that
  crosses their row beside the gates or between two where it fits, over a
  contact; a track along the row below or above them; any other shape on one
  side of each gate. Nothing in the picture says where, so one picture serves
  both PDKs: on gf180mcuD an `m3` column fits over the 0.52 µm of a contact
  between two gates, and on sky130A, over 0.28 µm, none does. Where no place
  holds, the lowering refuses, with the choice that can't hold, each of its
  options numbered, and what rules each out, as for the StrongARM's clock column
  on sky130A, which the picture draws between its internal node's column and the
  axis (shortened):

  > contradictory geometry constraints: these 9 can't all hold, whichever of its
  > options each choice among them takes: wire.C.jog-clock (L22C32) (m3, clk)
  > left of M1's gate at x = -4.5 to -4.2 um: via.C.clock.x \<= -4.65 um (option
  > 1\) ... order.wire.A.latch+1-pair.wire.C.jog-clock: wire.A.latch+1-pair
  > (L20C14) left of wire.C.jog-clock (L22C32) on m3: via.C.clock.x >=
  > pair.M1.d.sd.collect.via0.x + 0.63 um wire.C.jog-clock (L22C32) (m3, clk)
  > right of M2's gate at x = 4.2 to 4.5 um: via.C.clock.x >= 4.65 um (option 2)
  > ... same_metal("M1", "M2", coverage="none"): wire.C.jog-clock (L22C32) (m3,
  > clk), across the gates of M1 and M2 from y = 3.72 to 5.72 um, beside them or
  > between two where it fits, 15 of the gaps between them narrower than it: one
  > of its options 1 to 2 holds

  With `coverage="equal"`, the lowering places what crosses the members' rows so
  that their shares match: a column of a fixed width across a row of their
  gates, or one that ends at a point in it, along x; a track of a fixed height
  along the row, along y. Between the points where an edge of it meets an edge
  of a gate its area over each member's gates is linear in where it stands, so
  the solve chooses among those places as it chooses a side, and how far into
  one, and holds the shares within 1 %; any other shape it keeps off the gates,
  as with `"none"`. It adds no metal: where the shapes that the picture draws
  can't match the shares, wherever they stand, the lowering refuses, with the
  shares that part and the places that each shape can stand in, each row whole,
  as on the mirror bank on gf180mcuD, whose collectors cover M0's gates where
  the rows put them (`$past.0.21.0` is how far into its first place the
  statement's 22nd crossing shape stands, and `$binary.0.21.1` whether it stands
  in its second):

  > contradictory geometry constraints: these 3 can't all hold, with each binary
  > among them 0 or 1: same_metal("M0", "M1", "M2", "M3", "M4",
  > coverage="equal"): r1.vss.sd.collect.bus0 (L31C9) (m2, vss), along the gates
  > of M3 and M4 from x = -25.3 to 25.3 um: how far it stands past $row.r1 -
  > 0.14 um: $past.0.24.1 >= 0 um same_metal(...): m2 over M0's and M3's gates,
  > their shares of their gate area within 1 % of each other, as 2 times M0's
  > area under it less 1 times M3's: -85 \<= -$past.0.21.0 - 21 $binary.0.21.1 +
  > $past.0.24.1 \<= -69 (in 0.16 um2, each $past a 5 nm step) same_metal(...):
  > r4.vss.sd.collect.bus0 (L7C9) (m2, vss), along the gates of M3 and M4 from x
  > = -25.3 to 25.3 um: no further than $row.r4 + 0.14 um, where it stands
  > between the two: 0.105 um $binary.0.21.0 - $past.0.21.0 >= 0 um

  The room between the rows leaves the shares out, and the solve counts each
  shape's area alone, where two on one conductor overlap over a gate; the
  lowering checks the union after it.

  `finish` checks the drawn cell, the rows' own metal and what is drawn after
  the routing included, as the matching test measures it. The folded cascode's
  picture states `same_metal("MB1", "MB2", coverage="none")` and
  `same_metal("MB3", "M0", coverage="equal")`.

`expand` refuses a picture that breaks a statement, naming the cells, with what
the statement asks of the picture:

> clear("pair"): clk's m3 column at L22C29 is within pair's brackets; clk's m3
> column at L22C113 is within pair's brackets (pair's brackets, L22–23C10–132,
> hold the metal of M1.d, M10.d, inn, inp, tail and vss only, the rows' devices'
> terminals and bulks and their taps' nets)

That is the StrongARM, whose clock rises over its pair (the pair's matching
shortfall, "no unrelated conductors"), as `framework_tests`'s
`strongarm_picture_test` pins it. `finish` checks the drawn cell from its shapes
and those of the blocks placed in it, with their nets as the cell names them:

- for `shield`, each column of `net` on `m3` or above. A column is a vertical
  strip of a net's metal: its rectangles at one x, joined, taller than they are
  wide, and either taller than a via's pads on the layer that are long in y can
  be alone (an `m3` pad, sized to the layer's minimum area) or joining two vias
  one above the other: a wire between two vias, as short as the layer's minimum
  area lets it be with their pads, can be shorter than such a pad. At every
  height along the column, as the nearest metal of its layer on either side that
  isn't `net`'s, it has `by`'s:

  - nearer than another wire of the layer's least width would fit between at its
    least spacing from both, since the picture states no distance but the
    lowering might leave one;
  - with no other net's column on a neighbouring metal over it or between;
  - joined, through metal and the cuts between metals, to `by`'s tap rail (its
    `m1` over its tap) or its pin;

- for `clear`, that no shape of another net on any conductor that cuts join
  (`li` on SKY130, and the metals) crosses the rows' span, from the first row's
  top to the last's bottom, over the extent of their diffusion, as it checks a
  clear group's `m3`;

- for `spacing`, that on each metal from `m2` up every shape of a net of one set
  is the distance from every shape of a net of the other, edge to edge along x
  or along y, as the lowering's proof measures it, and that both sets have metal
  there;

- for `width`, that on each metal from `m2` up, or each that `layers=` names,
  every wire of each net is at least `nm` wide: a rectangle of its metal longer
  than a lone via's pads on the layer, which neither a wider one of its net
  covers (the pads under a wide track) nor is an array's pad, no bigger than its
  cuts and their enclosure; and that each net has metal there, and where
  `layers=` names its metals, metal, a wire or a via's pad, on each, and a wire
  on one of them;

- for `same_metal`, with `coverage="none"`, that no shape of any net, on a
  conductor that the matching test reads, covers any of each member's channels
  among the cell's own shapes, naming, for each member, each layer, its nets and
  the share of the member's gate area under that layer, as the matching test
  measures each layer; with `coverage="equal"`, that on each such layer the
  members' shares are within 1 % of each other, naming each share where they
  aren't; and that each member has its fingers times its multiplier there, as
  the matching test asks:

  > same_metal("M1", "M2", coverage="none"): m4 of a over 50 % of M2's gate area

  > same_metal("M1", "M2", coverage="equal"): m4 over 50 % of M2's, 0 % of M1's
  > gate area, 50 % apart, past 1 %

So a block that draws more after the picture, such as pins over the cell's
height across the rows, can't state what the picture keeps. A layout without a
picture states them with `Layout.state`, `shield`, `clear`, `spacing`, `width`
and `same_metal` from `ledare.layout.layout`, which raise a `LayoutError` rather
than a `PictureError`; a procedural layout keeps a spacing with `spacing` too,
draws a width with `width`, and keeps its metal off a matched group's gates, or
covers them alike, with `same_metal`
([procedural_layouts.md](procedural_layouts.md)).

Explain lists each statement and whether it holds, and for a spacing, the layers
where both sets are drawn, the generated orders that keep it on each, and, as
the explain binary runs the layout, the distance on each layer, with each PDK's
under "Between PDKs". Under `explaining()`, as the explain binary runs a block's
layout, `expand` lists a statement that the picture breaks rather than refusing
it, so that explain shows where; a block's explain test fails on one, which
would refuse to draw. The bank's:

```
Techniques:
  shield("ibias", by="vss"): holds: ibias's column at L2–36C77 flanked along each line by vss's metal of its layer, nearest on both sides, landing on vss's rails or being its port, with no other net's column over it or between them on a neighbouring layer
```

## What the expansion adds

The relative positions become spatial orders between neighbours that face each
other and could conflict, layer by layer: on a line, each item and the next on
it, and a row and the nearest item beyond each of its brackets, past what stands
within them or crosses one, such as a column over the row or a track that feeds
a column beyond it, so that a column drawn beside a row stands beside it; and
looking up from each item, every item that faces it in its columns on the
nearest line above it where one does, a row among them and what stands on the
row's line, such as a landing on its rail. Each order separates its items only
on the layers where they face; against a rail, or between items that share no
facing layer, it separates every layer, and against a row the row's own layers,
its diffusion, poly, contacts and `m1`, which keep an item's `m1` `m1`'s spacing
off the row and its other shapes on their side of it (see
[lowering.md](lowering.md#orders-withins-and-correspondences)). So a column
drawn beside a row that has none of its layers, such as an `m3` column beside a
row of transistors, stands beyond the row's end at every size, where one drawn
within the row's brackets may stand over it. Where it also stands within a wider
row's brackets, which hold it there, a size at which the narrower row grows past
the wider breaks the order, which nothing says before that size; explain lists
such columns ("Beside rows that have none of their layers, and within others'
brackets"). Two vias that one column joins get no order: the column puts one
below the other and joins their pads on its layer, which an order would keep a
spacing apart, so two tracks that rise to one column of their net are as close
as their other layers let them be (the four-track crossing's middle tracks, a
pitch of `m2` apart, as the outer ones). Where the lowering still can't prove a
separation between two drawn objects, such as their shapes on another layer or
diagonal neighbours, drawn on other lines and in other columns, which only the
proof can tell come close, the lowering completes their order in its solve, by
the IR's rule, of which the picture states nothing: any relation that keeps the
two apart, either left of the other or either below the other, wherever the
picture draws them, as its objective chooses, preferring none, and where all
else ties by line first, by line the earlier of the two in the graph's order
above the later first, left to right the earlier left of the later first
(decisions/routing.md, "A picture's layout completes its orders in the
lowering's solve, ..."); so a completed order may stand two objects otherwise
than the picture draws them. Where a block means the relation that the picture
draws, it states it, as `order(first, second, relation)`. A completed order is
on the layer of the two shapes (for a cut, with the metals around it, but for
the layer of a run that joins the two, a column or a track, whose pads on it may
overlap; for shapes on two layers, on every layer), and keeps apart the two
objects' own shapes, a wire's but not its ends' pads, which the proof checks on
their own, and of a straight run of several wires, the run's, named along it by
its wire that faces the other object. `Drawn.completed` holds the orders that
the solve took, which the block's picture test in `framework_tests` pins: on
sky130A, the double tail's picture's N column stood beside the clkb riser K,
which the rows left no room to stand above. The expansion's own orders are never
chosen.

Where the rows are too near for what the picture draws between them and the
layout pins the gaps, the error ends with the least gaps at which its
constraints hold (see [lowering.md](lowering.md#when-constraints-contradict)), a
diagnostic of the relations that the lowering states before its choices, every
via at one cut's room, with, where frames stand side by side, the orders that
the picture leaves one relation, which the lowering finds whatever the gaps: it
holds none of the solve's choices, a via's second cut or an order's side, so the
picture may need more room than it gives (decisions/routing.md, "A lowering that
can't hold on native rows says what room between them it needs").

A picture's rows are normally placed with `auto` gaps, which the lowering widens
to the room that the picture needs in its one solve (`place_rows`'s `auto`,
`at_least`; see [layout.md](layout.md#rows)): its decide pass solves the gaps
with the vias' rooms and the orders that the picture leaves open, and its draw
pass draws once on the rows that `lower` places again there, so that derived
gaps draw what they draw stated. Gaps that the picture's declarations keep each
other's images stand equal (see [Symmetry](#symmetry)). `draw` lowers once, and
`Drawn.seconds` says how long it took.

A column or point whose x no contact fixes stands where the lowering places it,
between what the orders keep either side of it, by its wires' length and the
picture's symmetry, so a change of the rows' gaps, or of what stands beside it,
may move it with no change of the picture: with `auto` gaps, the StrongARM's
clock columns stood ±1.12 µm from its axis on gf180mcuD rather than ±0.56.
Explain lists each ("Free left to right"), with how far the contacts bound it,
the column whose image it is, and the nearest that the orders keep left and
right of it, or nothing; what it is drawn beside but nothing orders it against,
such as an `m2` track's end beside an `m3` strap, which share no layer, is among
neither:

```text
  L22C29  wire.C.jog-clock (L22C29), the image of wire.D.jog-clock (L22C113): right of pair's M1.d sd contact 1 of 3 (x -5.10); left of wire.T.top-pmos+2 (L1C71) on the axis and pair's tail sd contact 4 of 7 (x 0.00)
```

A layout's golden entry counts and hashes the orders that `draw` completed
(`completed`, `completed_sha256`), apart from what was drawn, so that a changed
entry says whether they changed, and `--dump` lists them.

## How elements are named

The expansion names each routing object that it makes, and errors, explain and a
block's tests name them so. What a label draws is named after its row and
bundle: `pair.x.sd.collect` is the pair row's `x.sd` collector,
`pmos.clk.gate.access` an access, and `vdd.landing` a landing on the vdd row's
rail; a track that two rows share is named after both, the upper first,
`qd+tail.t.sd.collect`. The rest is named after the columns and lines it is
drawn in:

| Element | Named by | Example |
| -- | -- | -- |
| A via or a bend | its cell: its column, then its line | `via.N.high`, `bend.G+3.upper` |
| A landing on a collector's track | its cell | `landing.A.tail+1` |
| A horizontal wire | its line, and its ends' columns left to right | `wire.high.O-T` |
| A vertical wire | its column, and its ends' lines top to bottom | `wire.N.pmos-latch` |
| A run's free end | its cell | `end.O+3.pair` |
| An arrow to the cell's edge | its column (`↑` `↓`) or line (`←` `→`), and the edge | `edge.N.top`, `edge.high.left` |
| A rail's wire to the cell's edge, or to a landing beyond the row's bracket | its row, and the side, outward from the rail's end | `rail.vss.left`, `rail.vss.left.2` |
| A landing on a passive terminal, and the pin of what touches its label | its row and its label | `chain.R0.a.landing`, `chain.R0.b.pin` |

A landing on a track is named by its cell, as the picture's other vias are, and
not after its track, as a rail's landing is after its row (`vss.landing`): it is
its column's, which places it. A name under the track's
(`tail.tail.sd.collect.landing.2`) would number a track's landings left to
right, and messages and the orders that `draw` completes read a name under a
collector's as one of its own vias, drawn along the whole track.

A wire's end is the via or bend there, else its last cell. A column is named by
its letter in the header, and a line by its name in the margin, which a row's
first line takes from its row; where frames stand side by side, by its first
field that names a row or the line. Where they have none:

- A column is named after the nearest column left of it that has a letter, and
  how far it is from it: `N+3`. A line is named after the nearest named line
  above it: `pmos+1` is the line below the pmos row's first.
- With no named column left of it, or no named line above it, by its number, as
  the parser's messages count: `C29`, `L3`.

A margin name is a word of letters, digits and `_` that starts with a letter or
`_`, names one line only, and is neither a number of that kind (`L3`, `C29`) nor
a single capital letter, which reads as a column's: `parse` refuses others, so
that two elements never share a name by accident and a wire's ends read one way.
A row's lines but its first can't be named, as a name in the margin starts a
row, so what is drawn on them counts from the row (`pmos+1`). The margin is as
wide as the longest name and a space, and holds nothing but the names: `parse`
refuses anything else drawn in it, on any line or the header, which it would
otherwise read as blank.

Only the header of the pictures below an overlay names columns, not the
overlay's own, so that what the picture below draws keeps its names whatever
overlay is drawn on it: the double tail's feedback turned at its overlay's `T`
were at `F+21`, before its port. Two elements that would share a name are told
apart by a number after it (`.2`).

So an edit keeps every name that the picture's own names give: inserting and
deleting lines and columns, and moving columns, carry header and margin names
with what they name. A name that falls back changes where an edit comes between
its element and the name it counts from, or, for a number, anywhere before it. A
block's parameters that name a via that keeps one cut (`single_cuts`'s `at`)
name it again after an edit that renames it, which the edit tool doesn't see:
the old name may then name nothing, which the layout's `finish` refuses, a wire,
a via of another net or a via whose mirror image isn't named, which the lowering
refuses, or another via of the statement's nets, which then keeps one cut in its
place, unreported, even where it could take two (lowering.md, "Single cuts"). A
block's picture test in `framework_tests` pins names (its symmetry report, the
orders that `draw` completes, the edits that change what the picture means), so
where those fall back, name the column or the line in the picture, as the
StrongARM names its channel lines (`top`, `above`, `upper`, `mid`, `lower` and
`below` above its rows, `drain`, `jog` and `clock` among them).

Names decide no geometry. The lowering breaks ties in its objective in the order
in which the expansion makes its objects, kind by kind and each in reading
order, not in the order of their names, so renaming a column or a line moves
nothing: the StrongARM's picture test relabels its columns and lines (G as Q,
and each so that their names sort the other way round) and draws the same layout
(`test_relabelled_columns_and_lines_draw_the_same`), which fails if the ties or
the graph's order follow names, and the other picture blocks' tests relabel
theirs too, with the vias that the block's parameters name (`single_cuts`'s
`at`), which `relabelled_fingerprints` gives the test's draw the relabelling for
(`relabelled_statements`), and `fingerprints` renames as it renames the graph. A
via that can't take a second cut draws the same whether it is named or not, so
`fingerprints` fails where the renamed lowering finds other named vias than the
first, and a test's draw checks that the lowering found each, as the folded
cascode's does. Redrawing a picture, as an edit does, can still move what the
objective leaves free.

Messages give a name's position beside it, for finding it
(`its pin, wire.A.top-top+3 (L1C19), ends at no ↓`), and explain lists the
elements, the symmetry check's report and the contacts by position.

## One picture on several PDKs

A picture is one text for every PDK, but the contacts it refers to are the
native rows', which are placed from the block's sizes, so their number and their
order across nets differ between PDKs: the double tail's latch_n row has
`outp vss outp vss outn vss outn` on gf180mcuD and
`vss outp outp vss outn outn vss` on sky130A. A picture refers to contacts only
through relations, and most of them hold whatever the sizes:

- A bundle (`x.sd`) is all of the net's contacts in the row, and a collector
  between two labels takes them all; between labels of two rows, both rows', in
  whatever order each PDK places them. Which row's contact is its first, its
  last or its middle one can differ between PDKs, which explain's comparison
  reports, as more than counts.
- A via at a label's end is its first or last contact.
- Several labels of one net hand its contacts out left to right, if the net has
  as many contacts as labels on every PDK.

Three kinds of relation depend on the sizes:

- A `•` between a collector's two labels is the middle contact of an odd count
  and the gap between the middle two of an even one: it rises at a contact on
  one PDK and at a gap on another, and only an even count gives "an even bundle
  has no middle contact to join".
- The order of different nets' contacts. A picture that draws outp's collector
  left of vss's, and runs that keep them in that order, says so on every PDK,
  and the contacts may contradict it on one.
- The distance between two rows' contacts on a track that they share, which must
  be a via's pitch on every PDK (see **One track for two rows**): `expand`
  refuses windows that overlap, and `draw` contacts too near for a via each, on
  each PDK.

So draw with the first kind where you can, and check the others on every PDK.

**Explain shows the contacts.** It lists each row's contacts left to right on
the PDK it explains, with their x in µm, which of their net's they are, and the
elements that take each, by cell; a spine at a gap stands between the contacts
at its midpoint. A note that names a contact or a gap gives its x:
`rising on m3 at the gap between contacts 1 and 2 of 2 (x -3.04 and 3.04)`. The
OTA's bias row:

```
Contacts on gf180mcuD, left to right: x in µm, net and number, and the elements that take each:
  ...
  bias sd
      -4.56  vss 1 of 4    L15C11 vss.sd
      -3.04  tail 1 of 2   L14C11 tail.sd
      -1.52  vss 2 of 4    L15C11 vss.sd
       0.00  ibias 1 of 1  L13C10 ibias.sd+g
       0.00                L14C39 •, at the gap between tail 1 and 2
       1.52  vss 3 of 4    L15C11 vss.sd
       3.04  tail 2 of 2   L14C11 tail.sd
       4.56  vss 4 of 4    L15C11 vss.sd
  ...
```

**Explain compares the PDKs.** It expands the picture with the parameters of
every PDK that the target has, without lowering, and ends with where the picture
means something different on each:

- the elements whose notes differ apart from positions, with each PDK's words in
  braces. A difference only in a bundle's number of contacts, or in the number
  of a first or last contact, which the relations above absorb, is marked
  `(only counts differ)`; any other is not, such as which contact faces a stub's
  via, or a spine that rises at a gap on one PDK and at a contact on another:

  ```
  L14C39  • spine of bias.tail.sd.collect, rising on m3 at {gf180mcuD: the gap between contacts 1 and 2 of 2 | sky130A: contact 2 of 3}
  ```

- each PDK's contradicted claims (below);

- each PDK where the picture doesn't expand, with the error.

**Draw checks the claims.** An access lands in its contact's lane, a collector's
vias are on its contacts and its spine at one or between two, a vertical run
puts its ends in one column, and a row's ends are placed. So before it lowers,
`draw` compares with the contacts each order that the expansion states, by an
order or a horizontal run, between two things that the contacts fix, directly or
through runs and vias whose x is free; and each column whose ends they fix. It
raises a `PictureError` for an order whose side they contradict, or a column
whose ends they put at different x, naming the elements, the cells, the
contacts, their x and the PDK. A picture that holds where outp's contact is left
of vss's, on rows that put it right:

> the picture puts outp.sd's spine (L3C10) left of vss.sd's spine (L3C26),
> ordering the m3 run at L1C10 left of the m3 run at L1C26, but on gf180mcuD
> latch's vss sd contact 1 of 1, at x -0.80, is left of latch's outp sd contact
> 1 of 1, at x 0.80

The OTA with its input pair's length doubled, which moves the pair's contacts
but not the load's:

> the picture puts out.sd's spine (L3C50) and out.sd's spine (L6C50) in one
> column, along the m3 run at L4C50, but on gf180mcuD load's out sd contact 1 of
> 2 is at x 2.52 and pair's out sd contact 1 of 3 at x 4.52

It checks only orders that the expansion states, not every two elements that the
picture happens to draw apart, and only their side: spacing is the lowering's.
It checks again after each order that it adds from the lowering's proof (see
[What the expansion adds](#what-the-expansion-adds)).

Drawn order between elements that the expansion doesn't order isn't promised: it
states no order between items that share no layer, and the lowering keeps none.
One such case would mislead, so `draw` refuses it, and explain lists it: two
elements that the contacts put at one x, drawn side by side, in two columns on a
line that both span, such as a via drawn beside another net's column that passes
its line. The lowering puts both at that x, the column over the via, so draw
them in one column, the run that passes over in an overlay (see
[Composing pictures](#composing-pictures)). The StrongARM's picture, before it
drew its tail's column so:

> the picture draws the m3 run (L24C71) and clk.g's access (L24C73) side by
> side, but on gf180mcuD pair's tail sd contact 4 of 7 and tail's clk gate
> contact 1 of 1 put both at x 0.00: draw them in one column, and the run that
> passes over the other in an overlay

Elements at one x on lines apart, as on two rows' far sides, and elements drawn
in another order than their contacts', aren't refused: contacts that nothing
relates fall in another order on another PDK.

Explain lists the contradicted claims of the expansion on the PDK it explains.

## Writing

| ASCII | Kept |
| -- | -- |
| `-` and `\|`, a digit inside a run for its layer (`--4--`), else the default | the layer's line |
| `*` | `•`, or the bend or tee where runs of one layer meet |
| `%` | `◆`: a column's landing on a collector's track |
| `+` | a crossing |
| `=` | a rail's `─` |
| `^`, `v`, `:` | `↑`, `↓`, `↕`, against the label's word |
| `^`, `v`, `<`, `>` alone at a run's end | `↑`, `↓`, `←`, `→`: the run goes on to the cell's edge |
| `<`, `>` at a rail's end | `←`, `→`: the rail goes on to the cell's edge |
| `:` against a port's word | `↕`: the port exports the whole column it stands beside |
| `.` alone at a run's end | `◦`: the run it touches ends there at nothing |

Labels, ports, `+g` and comments are the same in both forms. An arrow may be
written a space apart from its word (`x.sd ↑`), and `v` must be, as `x.sdv`
reads as one word. The kept form is then a column narrower: if the label touches
something on its right, or a port follows it (`vss.sd ↓ @vss`), the arrow keeps
its column and the word moves right, else the word keeps its columns and the
arrow moves left. The label keeps what it touches, the port that follows it, the
stubs above and below its word, what its collector faces on other lines, and its
place among its bundle's labels, which hands out their contacts. Where the end
that moves would change one of those (a via one space off, a stub's end under
the word's first column or the space after it, or a column's end under the
arrow), the other end moves instead, and where neither can, a run one space off
on the side that moves grows a cell. Where nothing keeps them, `parse` asks for
the attached form. The formatter reads each constant on its own, so it doesn't
see what a collector faces in an overlay, a via that an overlay draws on the end
of a run that grows, what a collector faces across the seam between stacked
pictures, or the order of a channel line's labels that name a row in the other
picture: write such labels attached.

### Common mistakes

Each of these has cost an author a round trip. The parser refuses most of them
with the line and column and the fix; the first can also parse as something
else.

- **A label touches what stands up to a space from it** (see [Labels](#labels)):
  on its line, a run's end or a via directly beside the label (its word and
  arrow) or one space off, and a column's end directly above or below its word.
  A label one space from a run's end collects onto that run, without an error,
  so one that is to stand alone keeps two spaces from it. A run that ends at
  nothing can't end beside a label: "◦ touches a label: a run that ends at a
  label is drawn to it without an end; move one".
- **Vias never touch** (see [Wires](#wires)): two a line or a column apart are
  separated by a run if they connect and a space if they don't, also where one
  is an overlay's: "two vias touch; separate them with a run if they connect, or
  a space if they don't", or for an overlay's, "the overlay's via touches a via
  below, ...". Stacked vias are one `•`.
- **On a row's line, `m1` beside a word is a rail** (see [Wires](#wires)): `─`
  beside a bare net's word or a port's (`─@vin─`) makes every `─` on that line
  the row's rail (on a picture of frames, every `─` in the row's frame's
  columns), named by the word, as a tap row's rail is named, so an `m1` run with
  a port written in it on a row's line isn't a run: "tail has no rail", or for a
  row of resistors, its rail on a line other than its last. Write such a port on
  another layer (`━@vin━•─`), beside a column, or as a bare `@`, which takes its
  net from the run and names no rail (`R1.b ─@─ R2.a`).
- **A row of another frame is named in its own field** (see
  [Frames side by side](#frames-side-by-side)): `, driver` starts a row in the
  second frame, `driver` one in the first. A row named in another frame's field
  than its brackets' is refused: "a row's first line needs its name, in its
  frame's field of the margin"; two rows named in each other's fields, on the
  line where both frames start, are drawn in the wrong frames' columns, which
  `expand` refuses: "row source is drawn in the columns of frame first, field 1
  of the margin, but placed in frame second". A rail drawn on across a gap to
  another frame's rail would join rows that stand at their own heights: "the
  rails of power and power2 meet".
- **An arrow to the cell's edge stands at the picture's edge** (see
  [Pins at the cell's edge](#pins-at-the-cells-edge)): on its first or last
  line, or in its leftmost or rightmost column, with nothing drawn beyond it, a
  label, a bracket or a rail, in this picture or one stacked or overlaid on it:
  "↑ isn't on the picture's first line, line 1". On the first or last line, a
  label's `↑` or `↓` written a space from its word, over or under a column's
  line, could end the label or the column, and is refused: write it against its
  word.
- **A column or a bracket drawn a cell out of line** (see [Wires](#wires) and
  [Lines](#lines)) is refused where it breaks something, which its error names.
  A column drawn beside the via that it was to join, along its whole length,
  passes the via, which then has one layer: "a via joins two layers; this one
  has one, m2, and an m3 run passes beside it without joining it, at line 2,
  column 21: draw that run in the via's column, if they are to join"; for a
  track drawn a line off its via, "draw that run on the via's line". A column
  out of line for part of its length ends at nothing there. A row's bracket
  drawn out of line is named with its column on the row's first line: "chain:
  brackets move between lines: its \[ stands in column 14, where the row's first
  line, line 3, has it in column 13".

## Reading and editing

A block that has a stick diagram in `framework_tests/stick/`, which is to
replace its pictures (proposals/stick_blocks.md, steps 4 and 5), says the same
in both until its port: a change to its pictures, or to what its layout or
parameters state, is made in its diagram too, or
`//framework_tests:stick_pictures_test` fails, printing what each says.

Positions count as the parser's messages do, `line L, column C`: lines from the
first line below the header, columns from the left edge, both from 1. In stacked
pictures, lines run on through all of them.

- `bazel run //blocks/<block>:<block>_picture_explain` prints the picture with a
  ruler, an overlay's lines under the lines they draw on and where it covers
  them (see [Composing pictures](#composing-pictures)), then what each of its
  elements became, by line and column (a collector's contacts, which contact a
  `•` is, where an access lands, whether an access or a collector may stand
  inside its row over narrower fingers, what a port exports), the rows' contacts
  with their x, each column or point whose x no contact fixes, with the nearest
  that the orders keep left and right of it (see
  [What the expansion adds](#what-the-expansion-adds)), each column beside rows
  that have none of its layers and within others' brackets (see
  [What the expansion adds](#what-the-expansion-adds)), each symmetry
  declaration with the number of pairs of points that it maps onto each other
  and of points that it holds on its axis, the symmetry check's report, each
  statement of a technique and whether it holds (see [Techniques](#techniques))
  and the orders generated, then what the picture means differently on each PDK
  (see [One picture on several PDKs](#one-picture-on-several-pdks)). Use it to
  check a reading of the picture. Append `-- --pdk=sky130A` to explain the other
  PDK in full, or `-- --layout=module:generator` for another picture layout of
  the block. It doesn't lower anything, so it works on a picture that doesn't
  fit yet. In your own code, `expand(...).explain()` gives the same text for any
  picture, a scratch one included, but for what only the layout knows, which
  `draw` adds under `explaining()`: a spacing's distances, and the notes on
  ports that the schematic declares no edge for.
- `bazel run //ledare/layout/routing/pictures:edit -- ruler FILE [NAME...] [--over TOP]... [FIRST-LAST]`
  prints a picture from a Python file with line numbers and a column ruler, or
  only columns `FIRST` to `LAST` of a wide one. Several names are stacked, and
  `--over` draws the constant `TOP` over them, each with its call's layer
  defaults, as explain shows an overlay, with where it covers them; each further
  `--over` draws another over those before it, in order:
  `ruler blocks/resistor_preamp/resistor_preamp_layout.py ROUTING --over COLUMNS --over HEADS`
  counts lines as explain does.
- `... :edit -- check FILE...` reads every picture in the files and reports
  errors and pictures not in their kept form.
- `... :edit -- insert-columns FILE NAME AT [COUNT]`, and `delete-columns`,
  `insert-lines` and `delete-lines`, edit positions across the whole picture.
  `AT` is a number, or for columns a name in the header.
  - Runs, rails and bands across the boundary grow. A rail grows between two of
    its cells, up to a via landing on it, through the columns across it, and
    through its row's bracket where the rail is drawn beyond it, so that it
    shows on both sides of each.
  - On a line where the boundary falls in a label or between a label and what it
    touches, the columns go in beside the label instead.
  - An edit that would change what the picture says is refused: the runs and
    what they join, the vias, the labels and what each touches, rails, bands,
    names and edge arrows, and, from one line to another, which elements'
    columns overlap and the order of one bundle's labels by their first columns,
    the earlier line first where two start in one column, as the expansion hands
    out the bundle's contacts. So is deleting anything but blanks and the
    middles of runs, and inserting a line above an arrow at the top edge.
  - The tools edit one constant at a time and count its lines on their own.
    Explain and the parser's messages count through a stack, and an edit isn't
    checked against a stack, an overlay, a symmetry declaration or a statement
    of a technique: run `check`, the block's tests and `//framework_tests/...`
    after one.
  - A line or a column inserted or deleted inside a symmetric region (within a
    declaration's lines, between its named columns or rows) can move its axis by
    half a position. Points then lose their images and their correspondences
    drop out, which can change what the block draws, and where another
    declaration still matches them, no new position appears in the asymmetric
    report. After such an edit, compare explain's symmetry section, each
    declaration's number of pairs, with what it was, and run the block's picture
    test in `framework_tests`.
  - An edit works on the picture's kept form, whose positions `ruler` shows, and
    writes it back in that form.
- `... :edit -- move-column FILE NAME COLUMN BEFORE` moves a column to stand
  just before column `BEFORE`, the columns between shifting one place towards
  where it was; `... :edit -- swap-columns FILE NAME A B` swaps two. Columns are
  numbers or header names. A column past the picture's end holds nothing: moving
  it in inserts a column, as `insert-columns` does.
  - What stands in the column moves with it: its vertical runs, vias, bends and
    crossings, its edge arrows (↑ ↓), and its header name. A label that touches
    only the column goes along at the same distance: a port beside it, a label
    at one of its vias, a stub's label at the end of its run.
  - Runs that end at one of its vias or bends lengthen or shorten, crossing or
    no longer crossing the columns they pass, and keep an arrow (← →) at their
    other end. Runs that it crosses keep crossing it, and so does a rail: a
    column across a rail, or a via landing on one, moves along it. Everything
    else keeps its place among the columns that don't move.
  - The picture then says what it said, but for where the moved column, and what
    went along with it, stands against what it passed. Anything else is refused,
    saying why:
    - the column would cross a run or a rail it doesn't cross, or stop crossing
      one (passing a via or the end of that run);
    - a via would land on a run, splitting it, or a run would reach a via, a
      label, a rail or another run;
    - a via would pass the other end of its run;
    - a label touches the column and something else, or would land on something
      or next to another word;
    - a via would come within a blank of a label, or the column right beside a
      port, which would then touch it or stand between two columns;
    - the column or a label would enter or leave a row through its bracket, or
      the column would cross a run right beside one, where the run would read as
      ending;
    - where frames stand side by side, the column or a label would move from one
      frame's columns, or a gap between two, to another's, which relates it to
      the frames' rows otherwise;
    - a label would come before another of its bundle that it came after, or
      after one it came before, the earlier line coming first where two start in
      one column: that hands out the bundle's contacts;
    - on a line where the column holds nothing, a label or a bracket stands in
      it, or taking it out or putting it in would join two words or split one;
    - two header names would stand together.
  - Where one column crosses the other's feed, two columns can't trade places by
    moves; swap them. In the bank, `swap-columns FILE ROUTING C D` swaps outc's
    and outd's columns, and outc's feeds cross outd's column to reach their own.
  - Header names shared with a stacked or overlaid picture say where the
    pictures meet, and the move is checked against its own picture only: make
    the same move in each picture that draws in the columns it moves or passes,
    then run `check`, the block's tests and `//framework_tests/...`.
- `bazel run //:format -- FILE` rewrites the pictures in `*_picture.py` and
  `*_layout.py` files in their kept form, so a picture can be written or edited
  in ASCII. `bazel run //:format.check` reports pictures that aren't.

A picture in a block's Python is a module-level string constant that the module
passes to `parse`, directly, through `stack`, or through a local name. The tools
find pictures that way, with the layer defaults the call gives.

A block's picture test, in `framework_tests` with the other tests of Ledare that
use real blocks, checks the tools on its pictures with
`assert_edits_keep_routing` (`pictures/testing.py`). It makes every edit of one
line or column that they accept, at every position, and expands the block's
composed picture with its symmetry declarations (each composition's own, where
two layouts in one module declare different ones). `expand` may likewise be one
callback or a mapping from each `Composition` to its callback, when compositions
use different native rows or parameters; the mapping must name every composition
exactly. A composition names the constants as the block composes them,
`Composition(("BASE",), "TOP")` for one overlay, or a tuple of overlays in the
order drawn, `Composition(("BASE",), ("FIRST", "SECOND"))`, each over those
before it. The test checks the pictures of one module, every one of them, so
each layout file with pictures has a call of its own; a layout in a file of its
own that draws over another file's picture names that file's module as
`imported`, and that file's own call covers the rest of its pictures (Ledare's
own fixture, `edits_fixture_alternative.py`, is the example, as no block keeps
its pictures in two files; writing_a_block.md, "Keeping another layout").
Through the names of what the edit moved (most stay the same, see
[How elements are named](#how-elements-are-named)), the edit must keep the
routing graph, up to orders that the orders before imply (the lowering completes
the orders that the graph leaves out by the IR's rule, which reads nothing of
where the picture draws two objects); or move the picture against one it is
stacked with or overlaid on, which composing or expanding them refuses. The test
pins how many edits each picture takes with each outcome, and three kinds of
edit by name: those that change the routing graph or its orders, which the test
explains (with layered orders, a swap of two columns can change which of them
faces a row on every layer); those that change the correspondences or the
asymmetric report, or that the declarations refuse; and those that add an order
which the orders before imply only where a column stands at its ends. An order
is implied by others on a layer only through steps that name the layer or have
none. It doesn't lower the edited pictures. It also makes every move of a column
that holds something, to every place, and every swap of two, in each picture and
in all the pictures of a composition alike, which may change only the orders
between what went along with a moved column and what it passed. A move in one
picture that the composition takes but that changes what it says, as the tool,
which checks one picture, doesn't see, is pinned as unchecked. In a composition,
it also makes every edit of one line or column in each picture where it falls,
alike, as an author edits a picture and each overlaid on it: a column in every
picture that reaches it, and a line in the picture stacked there and in each
overlay whose lines go on across it. Made in one picture, such an edit moves it
against the others, which composing or expanding them refuses (misaligned); made
alike, it is checked as any other. A check too long for one shard splits between
two test classes, each trying one kind of edit and pinning its summary,
`only="lines and columns"` and `only="moves and swaps"`, which
`sharded_unittest` deals to shards of their own where the test's `shard_count`
gives each class one, as in the folded cascode's picture test.

**Errors.** `parse` and `expand` name the first problem and where it is, such as
`line 6, column 41: m1 ends hidden under m2, so it looks joined to it`, or
`pair.x.sd.collect.via2 is drawn unlike its image pair.out.sd.collect.via0` from
the symmetry check. `draw` raises the lowering's own errors, which name the
routing objects as [How elements are named](#how-elements-are-named) says:
`pair.x.sd.collect` is the pair row's `x.sd` collector, and `via.N.high` the via
drawn in column N on line high.
