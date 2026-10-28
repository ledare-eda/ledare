# Proposal: what building blocks taught us about Ledare, and the work in flight

Status: a list, not one design. It collects what the agents who built
!188 to !193, !206, !209, !210, !213, !215, !216, !217, !220, !229, !230,
!233, !234, !237, !238, !249 and !250 reported about Ledare itself (gaps,
footguns, error messages, ergonomics, tooling and docs), each claim about
the code checked against `main`, and the work that those merge requests
left in flight. Each item is small enough for a merge request of its
own, or names the proposal that holds its design, or says that the user
has deferred it. When one is done, remove it here and record any
decision in [decisions/](../decisions/); git keeps this list's history.

An item names the merge requests whose authors raised it:

| MR | What its author built |
|---|---|
| !188 | Wire widths in pictures, and the power switch that needs them |
| !189 | `auto` row gaps across the picture blocks |
| !190 | The low-offset OTA's picture |
| !191 | Monte Carlo dealt by device and checked by a confidence bound |
| !192 | The folded cascode's picture |
| !193 | Points held on their axis, and the StrongARM's derived gaps |
| !206 | The current DAC's picture |
| !209 | Rows of resistors among native rows, routed from pictures (composition.md's step 1) |
| !210 | The resistor-load preamplifier's picture (composition.md's step 2) |
| !213 | The voltage divider's pictures (composition.md's step 3) |
| !215 | A notation for a chain of resistors of any length, which the user decided against; what building it taught |
| !216 | Capacitor rows among native rows, routed from pictures (composition.md's step 4) |
| !217 | Frames of rows side by side, the gaps between them pinned, routed from one picture (composition.md's step 5) |
| !220 | The gaps between frames derived, the frames placed again by the rules at their new heights (composition.md's step 6) |
| !229 | Symmetry declarations within one frame (`frame=`), and the Miller OTA's pictures (composition.md's step 7) |
| !230 | The rows engine's routing deleted, its tests ported to native rows (composition.md's step 9) |
| !233 | A spec's DC states declared by `@operating_point`, or refused by `no_operating_point="why"` in its class statement (electromigration.md's step 1) |
| !234 | A port marked `↕` exports its whole column, and the Miller OTA's inputs' and the inverter stage's output's pins so |
| !237 | A spec check as build actions that write its reports, which its test only reads, and the qualification tables checked against them |
| !238 | The electromigration check's DC states on GF180MCU at one condition (electromigration.md's step 2) |
| !249 | The electromigration check at every MOSFET corner and the use's supplies, and a sweep's `em` column (electromigration.md's step 3) |
| !250 | SKY130's electromigration limits, at 90 °C, and the sky130A uses (electromigration.md's step 4) |

An item that several raised bit more than once. Citations name files
and functions rather than lines, which move.

## In flight

- **!191: Monte Carlo dealt by device, checked by its 95 % bound.** The
  remedies for the three checks that the bound fails, and the
  confidence level, are decided (its decisions and the blocks'
  requirements record them); its re-simulation and the blocks' README
  figures are under way.
- **An electromigration check**: designed in
  [electromigration.md](electromigration.md), which the user has
  decided. Its steps 1 to 4 are built (!233, !238, !249, !250): the
  declared hooks, and the DC check on GF180MCU and SKY130 at every MOSFET
  corner, with resistors and capacitors typical, and each supply of the
  use, with a sweep's `em` column; switching blocks and blocks of blocks
  aren't, nor the resistors' corners (step 8), nor step 7, which fixes
  every listed shortfall or records here what Ledare lacks to fix it.
  The Miller OTA's and the voltage divider's pictures fall short on
  gf180mcuD at their least widths and list it (`known_overcurrents`)
  until step 7 states their widths; the resistor-load preamplifier's
  falls short on sky130A in `vdd`'s `m1` run from its loads and the
  `via1` where it lands, which a `width` doesn't size, and lists them
  until step 7.
- **Gap 20, a collector of one side of a row's bundle**
  ([routing_pictures.md](routing_pictures.md)). The reason for it is
  the folded cascode's finger counts, and the resistor-load
  preamplifier's quad's (!210): their pictures draw the parameter
  files' finger counts only, which `drawable` checks, where the rows
  engine drew any. The picture's size, 82 lines by 309 columns, isn't a
  reason (decisions/authored_routing.md, "A picture draws a symmetric
  layout whole").
- **Gap 21, a large picture's lowering time**
  ([routing_pictures.md](routing_pictures.md)): the lowering's own time
  (!190, !200), the checks that drew the layout again (!203) and most of
  the lowerings that `draw` repeated (!205: the expansion orders an item
  against every item that faces it on the nearest line above, 19
  lowerings rather than 40 for the folded cascode) are done. Left are
  the lowerings that `draw` still repeats and the solves that the
  lowering's queries and tie-breaks make (gap 21's *Left*).
- **Dummies at the current mirror's ends: deferred.** Its area limit
  was its reason for none. With `auto` gaps a mirror with a dummy at
  each end fits (50.4 µm² against 65.5 on gf180mcuD, 37.3 against 45.75
  on sky130A), and its README now says "Nothing that the spec measures
  rewards them". Whether to add them, there and in the other picture
  blocks' matched rows, waits until the work above is done.

## First

The order that this list suggests, by how often each bites and what it
costs:

1. **Columns that move without a word under `auto`**
   ([Footguns](#footguns)): it can leave an asymmetric layout that only
   extraction catches.
2. **Tools to describe a layout and compare reports**
   ([Tooling](#tooling-and-iteration-time)): three authors each spent
   about 2 hours writing their own.
3. **Pictures that a sweep can't vary** ([Functionality
   gaps](#functionality-gaps)): six of the twelve picture blocks refuse
   other counts, and crossings' styles and places are fixed. The general
   remedy, a picture-editing tool, is deferred, and agents edit pictures by
   hand or with generators meanwhile; gap 20, in flight, would lift the
   folded cascode's and the resistor-load preamplifier's finger counts in
   the notation.

## Functionality gaps

- **GF180's resistors have no mismatch** (!191). A resistor's `mis_r`
  is a parameter of its subcircuit, 0 unless an instance sets it
  (`gf180mcuD.textproto`), so Monte Carlo samples on gf180mcuD vary no
  resistor. A statistic that depends on resistors alone is refused now
  (decisions/specs.md, "A statistic of samples that don't spread is
  refused"), but one of MOSFETs and resistors together, such as a
  resistor-load amplifier's offset, under-reports its spread without a
  word. *Proposal:* a mismatch added from the PDK's documented matching,
  as the MIM capacitors' is (`MismatchCell.added`), if it documents one.
- **Rows ordered against the vias that their own contacts escape to**
  (!205; gap 22 in [routing_pictures.md](routing_pictures.md)):
  unevaluated, but a probe found the current mirror 12 to 13 % and the
  power switch 20 % lower without those orders, their tracks over their
  own rows, which as a technique that a picture states, judged by the
  symmetry and matching tests, may be worth the evaluation. No author has
  met it yet.
- **Two shapes of one net at one x that `draw` can't order** (!206, !215;
  gap 18 in [routing_pictures.md](routing_pictures.md)). Where the proof
  lacks them apart, `draw` adds only the order that `Expansion.relate` finds
  from the two objects' extents in the picture, and an access's escape has
  none (only a collector's escapes take their collector's), nor has the
  notch that the lowering fills at a gate's access; so `draw` raises,
  whatever order the picture draws them in. Met in the preamplifier, and
  again in the current DAC, whose M0 drains, accessed below their rows with
  the gates accessed above at one x, cost two drafts; and in the
  resistor-load preamplifier (!210), whose reference drain, joined
  (`ref.sd↕`) to the replica's source facing it, which a collector takes
  too, the proof lacks apart from the collector's via on that contact, which
  a stub to the via replaced. Where `_completions` adds no order, `draw`
  re-raises the lowering's `Unproven`, which names the two objects without
  their cells (gap 18 quotes the three: `tail.ibias.gate.access.via (m1,
  ibias) and tail.ibias.sd.diode_bus (m1, ibias) lack a proven separation`,
  `r5.ibias.gate.access.via ... and r5.ibias.sd.access.escape ...`,
  `replica.ref.sd.collect.via1 ... and reference.ref.sd.join ...`) and asks
  for "a spatial order between the relevant segments", which a picture can't
  state against an annotation's strap or an access's escape, which it draws
  no place for (!215 met it again with the straps of its dropped join, `↔`).
  *Proposal:* an access's escape and its notch take the access's extent, as
  a collector's escapes take the collector's, so that `draw` orders them as
  drawn; or gap 18's own; and `draw` locates both objects of a lack that it
  can't complete, as it locates a conflict's, saying which has no extent.
- **Two runs that leave one terminal on one line are kept apart**
  (!210). The resistor-load preamplifier's loads' upper terminals each
  start two `m1` runs, to the other load's and to `vdd`'s strap at the
  cell's edge (`R1.a ─── R2.a────]───•`), which the expansion orders
  left to right as neighbours on the line, `m1`'s spacing apart, both
  within the terminal's window: a strip's head, 0.18 µm of window with
  one strip a load, can't hold them, and `drawable` refuses fewer than
  two strips a load by name. *Proposal:* runs that start at one
  terminal's label are one conductor there, with no order between them.
- **A picture can't join a terminal to its row's rail on `m1`** (!213).
  A run can't end at a rail, and a landing of `m1` alone joins nothing
  (pictures.md, "Landings on a rail"), so the voltage divider's last
  unit, whose ground end stands just above its tap's rail, joins it
  through vias and `m2`, where the authored construction draws one
  straight `m1` wire to the rail's pin: first a via each end, which with
  the rail as the ground's pin stood in the chain's path and put the
  ratio 0.14 % off on gf180mcuD, past its limit, and now an `m1` run to
  `vss`'s strap, the rail landed at its end and fed on `m2` to the
  strap. *Proposal:* an `m1`
  run that ends at a rail, on the rail's line, joins it, as a wire to
  the rail's pin does in authored routing: a column `│` down from the
  terminal's label to a tee (`┴`) drawn in the rail, which `parse`
  refuses now ("a bend's arms don't meet runs on every side").
- **A picture can't be edited structurally, so a sweep can't vary its counts
  or its alternatives** (!190, !192, !206, !210, !213, !215). A picture
  draws one count of what it names, devices or the places of a row's
  fingers, and one choice of each structural alternative, as a crossing's
  style and the channel it stands in, and only a hand edit changes either.
  Six of the twelve picture blocks refuse other counts by name: `drawable`
  in the preamplifier, the folded cascode and the resistor-load preamplifier
  and `_drawable` in the current DAC, the mirror bank's four reference
  fingers, and the voltage divider, which has a picture of each chain that
  its targets declare (!213); it is the most common reason why a picture
  block can't be swept over a size, which the agent-led search of
  concepts.md, "Where layout is going", needs; gap 20, a collector of one
  side of a row's bundle ([In flight](#in-flight)), would draw the folded
  cascode's and the resistor-load preamplifier's quad's fingers at any count
  in the notation. The rows engine stated a crossing's style as a plan
  statement that parameters could set; a picture draws one, so the
  StrongARM's crossing on four tracks is a layout of its own
  (`strongarm_four_tracks_layout.py`), which a sweep selects for
  all its variants or none ("Only a whole sweep draws another layout that a
  block keeps, and no variant", whose remedy is the cheaper one there).
  Authors wrote generators for their pictures in scratch code instead: four
  of them, two of about 600 lines and two of about 340 (!190, !192, !206,
  !210), for the current DAC's 58 lines and the resistor-load preamplifier's
  59, each with its overlay, each draft of the routing a change to the
  generator; one of 60 lines for the voltage divider's pictures, of five
  lines then (!213); and for !215's four pictures of ten lines (its dropped
  branch, 63b2c448), one that placed text at given columns, after four
  hand-typed drafts were refused. The edit tools insert, delete, move and
  swap columns but only insert and delete lines, so the resistor-load
  preamplifier's redraws used them for none: one moved its sources' track
  from next to the quad's rows to between its outputs' tracks, and its
  generator kept each side the other's mirror image. Trying a draft meant a
  scratch binary that places a block's rows at given parameters and draws a
  picture from a file (!213, !215). !215 drew the divider's every chain with
  a notation of its own, labels by net and an annotation that strapped
  neighbouring resistors (`↔`), which the user decided against: it worked
  unlike the rest of the notation, the picture showing neither the units nor
  which joints were strapped, which the schematic's nets decided, and it
  fixed one instance of this gap, where the user prefers a general means
  (the divider still took four pictures, one for each pair of its legs'
  parities). *Direction, deferred by the user:* a picture-editing tool, used
  from code and from the command line, that edits a picture's structure: the
  edits that keep what it says, as today's tools make, and explicit ones
  that change it, such as repeating a fragment with its labels renumbered,
  moving or swapping lines or mirroring a region, or changing a crossing's
  style or its channel; and with it, scaffolding a picture's bands and
  header from the placed rows, and drawing a draft on a block's rows at
  given parameters. A sweep would vary counts and structural alternatives
  through it, and authors and agents would stop writing generators of their
  own. Its design must reconcile that with what a block's pictures are,
  module-level constants that the edit tools, the formatter, explain and the
  picture tests read, not generated from the parameters
  (decisions/authored_routing.md, "A block's pictures are module-level
  constants ..."; decisions/blocks.md, the voltage divider's rejected
  "picture generated from the parameters"), and with a sweep's varying
  parameters only (decisions.md, "What a use requires of a block is data,
  which its spec reads"). Not designed; agents edit pictures by hand or with
  generators meanwhile, which they manage.
- **A port can't export a terminal** (!213). `@` exports a wire, where
  `Design.export` takes a terminal too, whose window is then the pin; a
  draft of the voltage divider's pictures drew its input's pin as an `m1`
  run from the terminal to the cell's left edge, as the run needs
  something at its other end. Low: a parent's `connect` would join
  neither, a resistor's head being shorter than its via's pad, and the
  divider's pins are `m3` straps now. *Proposal:* a port that touches a
  terminal's label and nothing else
  exports the terminal (`R0.a @vin`, which `expand` refuses now: "R0.a
  touches nothing").
- **A port beside `m1` on a row of resistors' line can't be named**
  (!213). `─` beside a port's name on a row's line makes the line the
  row's rail (pictures.md, "Common mistakes"), so a draft of the voltage
  divider's pictures exported its output, the `m1` run between two
  terminals, by a bare `@`, which takes its net from the run
  (`R1.b ─@─ R2.a`): the text doesn't
  say which port it is, only explain does ("port out, exporting
  wire.chain.O-O+2"). A row of resistors' rail is always its last line,
  so no other line of it needs the rule. *Proposal:* on a row of
  resistors' lines but its last, `─@out─` is a port.
- **An `m1` pin can't be widened for `connect`** (!213). `connect`
  lands a via stack on each pin, whose pad on the pin's layer must fit
  within the pin's height, 0.38 µm on gf180mcuD and 0.32 µm on sky130A,
  and `width` sizes wires from `m2` up only, so an `m1` run of the least
  width, as at a resistor's head (0.23 and 0.14 µm), can't be a pin that
  a parent joins. The voltage divider's pictures took their pins up to
  `m3` straps beside the row, which widened its cell by 0.92 µm on
  gf180mcuD and put two cuts between the chain and each of `vin`'s and
  `vss`'s pins, moving its ratio after layout by +0.057 % at 2 + 1.
  *Proposal:* `width` of `m1` runs outside a row's contact lanes, as
  between passive terminals; or `connect` extending an `m1` pin's metal
  to hold its pad, as the lowering fills a notch.
- **A capacitor's terminals are reached from above only, on another
  metal on each PDK** (!216). The bottom plate lies under both terminals,
  so a via that lands on one from below would stand on the plate, which
  `expand` refuses; none lands on terminal b from above either, its metal
  being only as wide as its cuts' enclosure, narrower than a via's pad
  (on SKY130 the lowering refused the `m4` pad, 1.18 µm wide, in the
  0.33 µm window, until `expand` refused it first), and on GF180MCU, whose
  `m5` is the top metal, none lands on terminal a: a via lands on terminal
  a on SKY130 only. A picture reaches a capacitor by runs on its terminals'
  metal out of its row, `m4` (`┅`) on SKY130 and `m5` (`┄`) on GF180MCU,
  so each of `capacitor_cases.py`'s pictures is one per PDK, the second
  the first with its glyphs replaced. The Miller OTA's pictures are per PDK
  anyway (composition.md, decision 5), and its paper compensation, a via
  on `RZ.b` and an `m5` run into `CC.a`, lowered as drawn in the fixture;
  but a block that draws one picture on both PDKs can't route a
  capacitor. *Proposal:* a run that takes its terminal's metal, drawn in
  a glyph that names no layer, as an arrow and `◦` name none, so that one
  text serves both.
- **A capacitor's row holds one capacitor** (!216). `capacitors(...)`
  refuses several and an axis, as no drawing of matched capacitors side
  by side exists, so a pair that the schematic declares symmetric (a
  fully differential stage's compensation, a sampling pair) has no row,
  and `Layout.capacitor`'s, which no picture routes, stand apart from the
  rows. Not the Miller OTA's, which has one `CC`. *Proposal:* a mirrored
  row of two capacitors on bottom plates of their own, as
  `capacitor_unit` draws them, once a block needs one.
- **A passive row keeps its clearance from every layer beside it**
  (!216). Stacking keeps a passive drawing's clearance from the box of
  every other row's shapes (`stacking._passive_gap`), as
  `Devices.clearance` asks of devices: a capacitor's, its bottom plate's
  1.2 µm from other metal of its layer, stands for every layer, so the
  fixtures' rows stand 1.2 to 1.4 µm from the capacitor where the
  descriptors give no rule between its layers and their diffusion, poly,
  `m1` or wells. Frames side by side (!217) are packed by
  `spacing.clearance`, which keeps the plate's space on its own layer only
  (`spacing.obstacles_of`), and keep a passive row's drawing's clearance
  from its envelope against every other frame's shapes besides
  (`native._clearance`), so a capacitor is kept from a stack's rows by one
  measure within its frame and beside it, at that cost either way. And as
  stacking keeps each layer's space between two passive rows,
  two capacitor rows on GF180MCU would stand DE.4's 20 µm apart, their
  NDMYs unmerged (`stacking._rules_gap`; read from the code, not
  measured). *Proposal:* stacking keeps a capacitor's own space on its
  plate's layer, as the lowering and the packing do, and draws one NDMY
  over capacitor rows nearer than its space.
- **A gap between frames is stated between the rows' envelopes, not
  between what it keeps apart** (!229). `place_frames` measures a gap
  from the rows' diffusion and taps; the wells reach past them, 0.43 µm
  each side on the Miller OTA's gf180mcuD rows. Its `stage_gap` meant
  the second stage's well 5 µm from the input pair's, as the rows
  engine's gap between boxes, wells included, kept it, and at
  `at_least(5000)` the pair's well-edge sums stood 0.0143 apart against
  a tolerance of 0.0149; so the parameter file states 5.86 µm, found by
  measuring the drawn wells, which holds while those rows' wells reach
  as far. *Proposal:* a gap between frames stated between two layers'
  edges, `at_least(5000, layer="nwell")`, where a block needs it.
- **`draw` can't order an access's escape, which has no place in the
  picture** (!229). The proof lacks two shapes of one net apart where
  nothing joins them, and `draw` adds the order that the picture states
  between their objects (`Expansion.relate`), but an access's escape has
  no extent in the picture (`_extent`), so a lack that names one can't
  be completed and `draw` raises. composition.md's Miller OTA drew M8's
  drain accessed up to `ibias`'s column on the axis and its gates
  accessed down to it: on gf180mcuD the gates' access's via stood below
  the drain's escape, both `ibias`, both at x = 0, and nothing could
  order them; the block joins M8's drain to its gates in its row
  instead (`ibias.sd+g`), which on sky130A at M8's fingers doubled lacks
  the gates' access's via apart from the diode's bus the same way.
  *Proposal:* an access's escape takes its access's extent, its label's
  line, so that `draw` relates it as it relates the access's via.
- **A step shorter than a spacing can't be drawn** (!229). Two runs that a
  column joins, one on each of two lines, face each other at the
  column's cells, and the expansion orders them a spacing apart there,
  as two items of different lines: the Miller OTA's sky130A `vss` run
  from the core's ground rail to the resistor's, drawn with a step to
  the resistor's rail's line, needed 0.63 µm between the step's runs on
  `m4`, where the two rails stood 50 nm apart, the frames aligned at their
  rows' bottoms (the block aligns them at the rails since, `align=("ground",
  "rz")`). *Proposal:* no order between two runs that the column between
  them joins, at the column's cells.
- **On sky130A, a parent's `connect` across the Miller OTA finds no room
  for its top-edge pins** (!229, !234). The inputs' and `ibias`'s pins
  reach the top edge, at y = 30.47 µm, the inputs' from their gates
  (`↕`), but the compensation's `m4` stands just below it, CC's `n`
  plate to y = 29.965 µm and `out`'s `m4` column to 30.165 µm, which
  leaves 0.305 µm, less than an `m4` wire and its spacing (0.3 µm each).
  So `Layout.connect` in a parent whose port is the net, whose trunk
  crosses the cell, refuses all three ("no room for a wire of inp across
  the blocks", in !234's review); a trunk that ends at the pin, from a
  block placed to the left, joins them, and on gf180mcuD a trunk across
  the cell joins all three, at y = 29.245 µm. Such a parent draws its
  own route on sky130A. *Proposal:* `connect` runs a trunk past the edge
  that every pin it joins reaches, outside the cells, or a block keeps
  an `m4` lane free below an edge where its schematic says that a parent
  joins its ports.
- **Nothing routes rows that no picture was written for** (!230). The
  rows engine routed any rows; a picture routes the rows it was drawn
  for. So the tests over a matrix of devices now check placement alone:
  `rows_check_test`'s 41 cases (one to four fingers, widths from the
  narrowest to 10 µm, lengths to 2 µm, multipliers split across rows,
  mirrored halves drawn unalike, dummies at rows that end on other nets
  than their bulk) pass DRC unrouted, `m1`'s least area exempted on the
  contacts, and the checks of `finish` that an open cell can pass, but
  no LVS, so an extraction of devices at those sizes is checked only
  where a block draws them; dummies tied where they are keep LVS on rows
  of their own (`routing/pictures/dummy_cases.py`), and a dummy whose
  gate is routed only in the resistor-load preamplifier, on sky130A; and
  `fingers_test`'s 400 random pictures per PDK, which the engine drew
  whole, are placed only. *Proposal:* the quick automatic default that
  decisions.md's "Routing is authored on placed terminals, ..." leaves
  to be built, first for a row of transistors and its taps, a column per
  net, which the matrix needs.
- **A PMOS-only block can't place a substrate tap** (!188).
  `place_rows` refuses `tap("vss")` where no NMOS row has `vss` as its
  bulk (`rows/checking.py`). A tap drawn by hand can't go before
  `place_rows` when `auto` gaps widen the rows (`Layout._widened`
  refuses shapes drawn before the rows), nor after `draw` beside the
  rows where a pin reaches the cell's edge (`finish`). The power
  switch's tap stands left of its rows, drawn after the routing, which
  makes the cell 2.5 µm wider. A capacitor's row has no tap of its own,
  and `place_rows` refuses a tap row beside one with no transistors ("no
  row has transistors", `capacitor_rows_test`), so a cell of capacitor
  rows alone has no tap on its substrate but one drawn after the routing
  (!216). *Proposal:* a
  substrate tap row in `place_rows` whatever the rows' polarity, or let
  `_widened` move shapes tied to a row.
- **Coupling is coarse to control under `auto`** (!193, !210, !229).
  Derived gaps put metal at its least spacing. The levers are a gap stated
  `at_least(...)`, a shield, and `spacing(a, b, times=k)`: per pair of
  sets of nets, a whole multiple, on every metal from `m2` up
  (`pictures/statements.py`). Keeping the StrongARM's clock off its
  outputs on gf180mcuD took eight extraction runs, and its latch–pair
  gap stays `at_least(1200)`; each try was a patched layout, as gaps
  can't be swept (see [Tooling](#tooling-and-iteration-time)). The
  resistor-load preamplifier's outputs, whose coupling to each other
  counts twice in their difference, coupled 3.51 fF in its first draft
  (the rows engine's layout: 2.36), and its bandwidth after layout was
  2.1 % below what the picture as built gives (775.4 against 792.1 MHz);
  `spacing(("outn",), ("outp",), times=2)` would hold on the crossing's
  four tracks too, whose lines alternate the two nets and which the half
  turn balances, so the picture kept them apart by order instead, an
  input's column between their columns and the tail's track between
  their tracks, for 1.65 fF (!210; gap 12 in
  [routing_pictures.md](routing_pictures.md)). On sky130A the Miller
  OTA's compensation, beside the core at the 1.87 µm that the routing
  needs, coupled CC's bottom plate, `out`, to the inputs' wiring unequally
  (0.3495 fF `inn`, 0.3655 `inp`, 1.17 of the symmetry test's
  tolerance); the lever was a least gap between the frames,
  `compensation_gap`, 5 µm by a sweep of five values, 96 µm² of the cell
  (!229). *Proposal:* spacing per layer or per channel, or let the
  lowering weigh declared sensitive nets when it places what is free.
- **A width is per net** (`width(nets, nm)`, !192). Widening the
  folded cascode's supplies also widened the two `m2` tracks that
  collect the mirror's and the lower sink row's sources, which needed
  the width only for their vias. *Proposal:* a width per column or per
  run.
- **A width sizes only `m2` and up** (!250), so a supply's current on an
  `m1` run can't be widened: `m1` segments keep their least width, and a
  via that one meets stays one cut at that layer (routing.md, "Wire
  widths"). The resistor-load preamplifier's picture draws `vdd` from
  its loads' heads to its straps on one `m1` run, 0.14 µm, which a
  parent joining one strap alone fills with the tail's 0.417 mA: 1.06 of
  SKY130's `m1` limit at 90 °C, and 1.44 of the one `via1` where it
  lands. `width("vdd", 600)` widens the straps to 0.6 µm and leaves both
  as they were, so the block lists them (`known_overcurrents`), which
  step 7 of [electromigration.md](electromigration.md) must fix or
  record here. *Proposal:* the picture draws such a run on `m2`, from a
  via at each head, which a width sizes, each head's `via1` carrying one
  strip's share (about 0.1 mA, 0.36 of its limit); or a width that sizes
  a named net's `m1` runs where they aren't a row's contacts' lanes.
- **A spec fixes its Monte Carlo sample count** (`MonteCarlo(bench,
  samples)` in `@spec`, !192). No sweep or command line can scale it,
  so an 800-sample comparison took scratch code. *Proposal:* a sweep
  option that scales every Monte Carlo bench's samples.
- **Nothing checks a PDK descriptor against its deck's rules** (!188).
  GF180's rule for large via arrays was missing until !188.
  `tech_test.py` checks that each descriptor has the rules that the
  layout code looks up, and pins a few values from the manuals, but
  reads no deck; the conformance tests check simulation only.
  *Proposal:* a test per descriptor that compares the rules it states
  with the deck's.
- **No dimension of conditions for the resistors' and capacitors'
  corners** (!249). decisions/pdks_and_tools.md, "Corners vary MOSFETs
  only", says that they "will be a separate dimension of conditions";
  none exists, so no spec and no check simulates GF180MCU's `res_ff` and
  `res_ss` sections or SKY130's `ll`, `hh`, `hl` and `lh`, though a
  resistor's current moves with them. The electromigration check holds
  the voltage divider to its limits with typical resistors: at `res_ff`,
  its MOSFETs at tt, it draws 1.243 times as much (306 µA at 125 °C and
  1.1 of the supply), its worst wire 1.99 of its limit rather than 1.60,
  and wires and cuts that pass at typical resistors would fall short
  (electromigration.md, "What it would find today"). *Proposal:* the
  dimension that the decision names, each descriptor giving its sections,
  which specs and the electromigration check could then take:
  electromigration.md's step 8 plans it for the check.

## Footguns

- **Columns that move without a word under `auto`** (!189, !193, !206).
  A change of gaps moves the columns that no constraint fixes, and
  `draw` may complete an order that the picture leaves open the other
  way round (which of two shapes stands left). With `auto` gaps the
  StrongARM's clock columns moved from ±0.56 to ±1.12 µm on gf180mcuD
  and from ±0.63 to ±1.86 µm on sky130A (its README, "The rows' gaps").
  Explain lowers nothing (`explain.py`), so it shows no free ranges; a
  golden shows that a drawing changed, not what moved, and only the
  framework tests' pins say that. !193 fixed one case, a point that is
  its own image, which nothing held on its axis, and a later change
  another, a column drawn beyond a row's bracket, which nothing ordered
  against the row where something stood within the bracket or crossed it
  (decisions/authored_routing.md, "A row is ordered against the nearest
  item beyond each of its brackets, ..."); `finish`, which checks the rows
  kept clear, passed that case's draft, its columns over the rows being of
  their own nets (!206). The resistor-load preamplifier's `vss` straps,
  drawn left of the quad's tracks' ends, stand over the tracks, 1.3 µm in
  from their ends (!210): `m3` and `m2` share no layer, so nothing orders
  them. The
  Miller OTA's `x` column (!229), whose spines may stand anywhere in their
  collectors' gaps between `x`'s middle contacts, crossed the mirror's row
  over one of M3's gates on sky130A, 7.62 % of its gate area under `m3`
  against M4's 0.375 %, which only the matching test's same metal found
  (the picture now ends `x`'s column above the row, and stands `y`'s,
  which crosses it, on the axis, where it is held). And a column in a gap
  is ordered against only the rows whose lines it passes: the Miller OTA's
  sky130A lane for `y` (!229), drawn beside RZ's lines only, wasn't
  ordered against CC above them, which is wider, so with a short RZ under
  a taller driver row (the 1 pF sweep's original sizing) `y`'s run along
  RZ's line stood within reach of CC's terminals, and the proof refused
  it at those sizes only; the lane now passes CC's lines too.
  *Proposal:* explain lists the points that no constraint fixes, and the
  layout golden records the orders that `draw` completes, so that a
  changed golden says which order changed. The tools under
  [Tooling](#tooling-and-iteration-time) that describe a layout would
  show the rest.
- **On sky130A, a full-height strap extracts more coupling with resistor
  networks than without** (!230). `check_test`'s `STAGE`, two NMOS over
  their tap with `g`'s pin a strap from the bottom edge to the top
  (`@g↕`), extracted 0.80 fF from `g` to `s` with networks and 0.62 fF
  without; Ledare's inverter fixture's `vdd` 0.90 against 0.80 fF to
  `vss`. With `g`'s pin its column's top wire, both give 0.62 fF, and so
  does the extraction without networks of `eda._flat`'s flattened copy,
  so the labels aren't the cause; gf180mcuD agrees in every case.
  `check_test`'s capacitance test now draws that pin as the top wire
  (`CHAIN`, whose comment has the numbers), and
  `test_extraction_of_a_strap_pins_capacitance` pins the strap's ratio
  between 1.1 and 1.5 on sky130A, so that it fails once the difference
  is fixed, or if it grows. The inverter block's supplies are such
  straps, so its post-layout netlist may count the difference too.
  *Proposal:* find which of Magic's steps adds it, then fix it or record
  it in decisions/verification.md.
- **A port that declares no edge may be drawn to one edge, without a
  word** (!210). The rows engine refused a port's pins that reach one
  edge where the schematic declares none, as a parent may then join the
  port anywhere along the cell (layout.md, "Pins and the edges a parent
  joins"); a picture's arrow on such a port is allowed (pictures.md,
  "Pins at the cell's edge"), and nothing compares the drawn pin with
  the schematic. The resistor-load preamplifier's picture drew its
  inputs and `ibias` to the bottom edge with no edge in its schematic
  until its review asked for `edge="bottom"`, which the current DAC
  declares on the ports that its picture draws so; declared late, it
  made another module, whose whole spec ran again. *Proposal:* `draw`
  refuses an arrow that takes a port without an edge to one edge only,
  unless the port is a strap, and asks for the edge in the schematic.
- **Where a pin stands on its net decides what lies in series, which only
  the spec after layout shows** (!213, !215). The voltage divider's draft
  with its tap's rail as `vss`'s pin passed DRC, LVS and the matching and
  symmetry tests, and failed its ratio after layout, 0.14 % off on
  gf180mcuD: the two vias that join the last unit to the rail, 9.6 Ω, stood
  between the chain and the pin. The authored construction it replaced had
  `out`'s port at one end of its joint, so all of the joint's 0.55 Ω stood
  on the lower leg's side of it, which alone would move the ratio by
  0.007 %; its ratio after layout was +0.0041 %, and the first picture's,
  with `out`'s pin within the joint, −0.0003 %, a difference of 0.0044 %
  that nothing pointed at. The divider's `m3` pins, which a parent's
  `connect` needs, put two cuts between the chain and each of `vin`'s and
  `vss`'s pins, +0.057 % at 2 + 1 on gf180mcuD. They weigh the more, the
  smaller the part of the chain that their leg is: !215's pictures (its
  dropped branch, 63b2c448), which drew every chain with the same `m3` pins,
  measured +0.1026 % at 3 + 1 on gf180mcuD, past the limit, and its review
  +0.1146 % at 4 + 1 and +0.1355 % at 5 + 1, each with a bottom leg of one
  unit, where the authored construction, whose pins have none of those vias,
  had 0.0036 % at 3 + 1. Its qualification sweep alone showed it; the
  divider's pictures on `main` draw none of those chains. The picture shows
  what joins what, not where current flows from a pin. *Proposal:* the
  extraction lists each port's resistance to each device terminal on its
  net, which a block with a ratio or a sense point reads, as the symmetry
  test reads couplings.
- **With frames aligned at their tops, a pin stated on a side edge counts
  from a row that the room moves** (!217). A cell's y = 0 is the first
  frame's bottom row's, where `place_frames` puts it again whenever it
  places the frames again, and `pins_at` states a left or right edge's pin
  from it; the room of frames aligned at their tops keeps their top rows
  and moves the bottom ones, while the pin's boundary stays at its y, so
  for such a block the room may differ from what placing the frames there
  draws (read from `_frames_room` and `_anchors`; no block states one).
  !220, freeing the gaps between frames, kept the aligned rows too: the
  room and placement both keep the first frame at x = 0, so only such a
  pin tells the two apart. The Miller OTA, frames aligned at their tops
  on gf180mcuD, states no pins (its parameters have no `pins`), so its
  pictures (!229) didn't tie them either. *Proposal:* the
  room keeps the first frame's bottom row where a side edge's pin is
  stated, its aligned rows tied to it.
- **A check of what a gap moves was written for one frame** (!220).
  `_check_mirrored_rows` summed a matched group's places below each gap
  that the lowering derives, the rows that the gap moves where one frame
  stands. Where frames aligned at their bottoms stand side by side, a gap
  between a frame's rows moves the rows above it against the other
  frames, so for a group in two frames the check refused layouts whose
  centroids no gap moves and passed ones that it moves, without a word,
  as no block places such a group; !220 counts the rows away from the
  aligned row, and its test fails on the old count. `_gaps_together`,
  which pairs the gaps that a declaration within a frame keeps images
  since !229, indexes them by `NativeRows.adjacent`; any check by gap after
  it needs the same side; and which gaps move a gap between frames, a
  pinned one among them, `_moving_frames` works out apart. *Proposal:*
  `NativeRows` says which rows each gap moves against the others, and
  which gaps move each gap between frames, which every check reads.
- **Nothing says that the rules set a pinned gap between frames, which
  moves when the frames are placed again** (!220; measured with
  `native.place_frames` at wider rows, not met in a draw). A pinned gap
  between frames is the stated least or what the rules between the frames
  ask at their heights, as its contract says, so placing the frames again
  may narrow it as well as widen it, a frame beyond it moving nearer:
  `frame_cases.py`'s BOTTOM at gaps (0, 0), the second stage's middle gap
  4 µm wider, goes from 2260 to 860 nm between the stages and from 1630 to
  1430 before the compensation on gf180mcuD, and from 1620 to 620 and from
  1375 to 1320 on sky130A. That is right: kept at least as placed, a stated
  gap would draw what the placements tried decided, where a stated gap
  draws what the same gap derived draws. But the frames' description gives
  such a gap as placed beside its stated value, without saying that the
  rules set it, and an error whose routing fit the wider gap says that the
  pinned gap needs room, though the frames stood far enough apart before;
  !220's own check of matched groups across frames exempted pinned gaps
  until its review found that one moved MN2 towards MN1 (decisions/
  authored_routing.md, "A group in several rows across a derived gap is
  declared symmetric top to bottom"). *Proposal:* the frames' description,
  and an error's room that names a pinned gap between frames, say where the
  rules at the frames' heights set it rather than its stated value.
- **A picture's symmetry check passes and the extracted symmetry test
  fails** (!190): a rail's coupling beside a half-turn crossing, unequal
  via counts on mirrored paths. Each retry costs 3 to 10 minutes.
  *Proposal:* explain warns of a crossing beside a rail and of unequal
  via counts on mirrored paths. It is one of three checks that explain
  or `expand` could make without lowering, with the free points of the
  first footgun above and the spacings under
  [Tooling](#tooling-and-iteration-time).
- **Editing sources while a sweep or build runs changes what later
  variants run** (!188, !191): runfiles link into the source tree, and
  each of a sweep's workers imports the layout generator
  (`runner.layout_generator`) and reads its variant's parameter file
  when it reaches the variant; one variant read 33.73 mV, its rerun
  33.76. AGENTS.md and sweeps.md say so. *Proposal:* have a sweep
  snapshot its sources or warn.
- **A lowering given no object spaces says to add an order** (!216).
  Pictures pass `native.object_spaces`; authored code that passes
  `object_layers` alone, as the double tail's authored layout and
  `assistance_case.py` do, gets orders that keep a capacitor row's bound
  only its layer's space, and the proof's lack, "via.O.cc+1 (m4, out) and
  row.cc (m4, out) lack a proven separation of 1.2 um from a MIM
  capacitor's bottom plate, which nothing joins; add a spatial order
  ...", whose remedy doesn't help: the order is there, too narrow.
  *Proposal:* the message names `object_spaces` where the object holds a
  plate, or `lower` takes the native rows whole (see "`lower` takes the
  native rows as parallel mappings").
- **A net's shapes overlap, so a check that reads them as wires counts
  metal twice** (!238). Ledare's layouts draw a net's metal on a layer as
  rectangles that overlap: a track over the pads of its vias, segments of
  one wire over each other, a strap beside an offset shape of its net
  (the Miller OTA's `x` `m1`, a 0.23 µm strap and a 0.26 µm one 15 nm
  apart). Taken as wires, overlapping shapes are parallel ones, each
  carrying part of the current: the electromigration proposal's probe
  read the Miller OTA's `vdd` `m2` track, a strip over two pads, at 0.99
  of its limit where it carries 1.98. `geometry.union_area` gives a
  union's area and nothing of its shape; the electromigration check
  meshes each net's union itself (`electromigration._mesh`).
  *Proposal:* the union of a net's shapes on a layer, as rectangles on
  the shapes' own edges, in geometry.py, for a check that measures
  metal.
- **`corners()` is a constant, not the PDK's list** (!249).
  `conditions.corners()` returns `ALL_CORNERS` and doesn't read the
  descriptor's `simulation.corners`; pdk_test.py pins every descriptor's
  list to the same five, so a PDK with another list fails there. But
  `Conditions.resolve(pdk)` has the PDK, and electromigration.md said
  "the descriptor's `corners`, which `corners()` reads", until !249's
  review. *Proposal:* `corners()` resolved against the descriptor, or
  its docstring naming the test that pins the two together.
- **A field of a check's report redraws every block's layout** (!249).
  spec_report.proto imports verification.proto for `LvsReport` alone,
  and every block's code depends on `//ic/ledare/spec:spec`, whose
  reports are spec_report.proto's, so its layout action's closure holds
  every report of verification.proto, the symmetry, matching and
  electromigration tests' too: !249's fields of `ElectromigrationReport`
  reran all 49 layout actions and the checks that read them, which no
  layout reads. *Proposal:* `LvsReport` in a proto of its own, which
  spec_report.proto imports instead.

## Usability and ergonomics

- **A bench that builds its testbench only inside its preparation has
  none to declare** (!233). A DC state returns a testbench without
  simulating it, so a bench needs a method that builds it, which its
  preparation calls too. Of the ten benches that the eleven declaring
  specs read (the two OTAs share one), nine had one (`testbench`,
  `follower_testbench`, the power switch's `on`; the resistor-load
  preamplifier's inherits the preamplifier's); the voltage divider's
  built its testbench in `_prepare_measure`, and gained `testbench()`,
  which builds the same netlist, so its simulations stayed cached.
  writing_a_block.md asks for such a method; nothing checks that a bench
  has one. The six refusing blocks' benches have none, which step 5's
  activities will need.
- **The edit tools refuse an edit that moves one label's word past another's
  on another line**, though the expansion orders neither (!215). Which
  elements' columns overlap from one line to another is part of what an edit
  must keep (`columns_changed`), and a label's word counts as an element, a
  port's, a terminal's and an annotation's too, which no order of the
  expansion names. In the voltage divider's `UNITS2_1`, every insertion of a
  column from column 11 to 20, from just right of `vin`'s strap to just
  right of `R0.a`'s and `R0.b`'s words, is refused: `@vin↕`, beside the
  strap, overlaps `R0.a` and `R0.b` below it by one column, and the edit
  shifts one word and not the others (at columns 19 and 20, `R0.b`'s run
  moves past it too). So a word's length decides which edits are taken
  (!234): `@inp↕` in the Miller OTA's gf180mcuD picture, a column wider
  than `@inp`, which starts a column further left, made the insertion of a
  column at 92 acceptable, which the tools refused on main ("which
  elements face each other from one line to another"), and the picture
  test's pinned summary of the edits changed with it. *Proposal:* the
  words of ports, of terminals' labels and of annotations don't face
  (`Span.faces`), as nothing is ordered against them, keeping a
  collector's labels, whose columns its track's extent takes.
- **`Layout.connect` finds no height on a short pin beside its own via**
  (!210). It tries the lowest height where its wire's via keeps the
  space from every other shape, or just above another, but none where the
  via's pad overlaps a via of the pin's own net (`_free_y` in
  `layout.py`): on the resistor-load preamplifier's first `ibias` pin,
  0.99 µm from the bottom edge to its gate's access via, the space left
  below that via was too little and overlapping it no candidate, so
  `connect("ibias")` found "no room". The layout turned the lower tail
  row to put its gate above it, a pin of 4.04 µm. *Proposal:* add the
  heights where the via's pad meets a via of its net to the candidates.
- **A tap row's rail width is an argument of `place_rows`, not of
  `tap()`** (!188). It was kept off `tap()` because the rows engine's plan
  proto had to hold every field of `Taps`; since !230 nothing does, so a
  tap row's settings split between `tap()` and
  `place_rows(rail_widths=...)` for no reason left. *Proposal:*
  `tap(..., rail_width=nm)`.
- **`finish` numbers native rows without their passive rows**
  (`techniques.undummied`, from `Layout.finish`). Where a row's drawn
  dummies differ from what it states, the message names the row as
  `rows[k]` among the rows of transistors and taps only, so with a
  passive row above it its `rows[k]` isn't the one that `place_rows` was
  given; the row's repr beside it says which. Native placement's own
  error numbers them as `place_rows` takes them. *Proposal:* the same
  numbering there.
- **`lower` takes the native rows as parallel mappings** (!216).
  `pins`, `objects`, `object_layers` and now `object_spaces` are four
  views of `NativeRows` that every caller passes and `renaming.reversing`
  renames one by one, and `room_test` calls `_lower` positionally, so the
  new argument failed its type check until it was made keyword-only.
  Frames side by side (!217) made `_anchored` return five mappings (the
  rows' and frames' offsets, each pin's and object's row, and each one's
  frame), and the x of native geometry, from `$zero` before, from its
  frame's offset in seven places of `_lower` and its helpers: pin windows,
  a rail's continuing wire, objects, shapes that move in a proof,
  correspondences' centres, the cell's edges and pins moved with the rows.
  *Proposal:* `lower` and `room` take one value of named objects with
  their layers and spaces, which `NativeRows` gives, each object's row
  and frame among them.
- **Each kind of passive row is a branch in two dozen places** (!216). A
  capacitor's row took `isinstance` tests in `native.py` (11),
  `layout.py` (7), `expansion.py` (5) and `techniques.py`, and three
  messages that said "row of resistors" where they meant either kind.
  *Proposal:* native placement gives each passive row its data once (its
  drawing, terminals, rail or none, own spaces, and the lines its labels
  stand on), which the layout and the expansion read rather than its
  kind.
- **Two readers of a picture's rows and rails, and two room solvers**
  (!217, !220). So that every one-frame picture reads, errs and expands as it
  did, and every one-frame layout's room is what it was, `picture.py`
  reads frames' rows and rails by readers of their own (`_frame_bands`,
  `_frame_rails`, `_frame_rail_labels`) beside `_bands` and the rail
  lines, and `lowering.py` finds the frames' room by `_frames_room`
  beside `_lowest_room`, which solves by differences' least values where
  it can, where the frames' room always runs the metric solve, as its
  objective needs sums. A fix in one reader or solver misses the other.
  And two widening loops, `lower`'s and `draw`'s, each of which decides
  whether a gap may widen and calls `Layout._widened`: !220 changed the
  room's hold in `_frames_room` alone, but had to change the question
  whether any gap may widen in five places (both loops, `_reported` and
  `_check_mirrored_rows`), now `NativeRows.any_free`, and the call in
  both loops. *Proposal:* one
  reader and one solver, a one-frame picture and layout being one frame,
  in a change that may move one-frame rooms' tie-breaks and messages,
  with the goldens and the picture tests as its check; and one widening
  loop that `lower` and `draw` share.
- **A picture of frames is wide, and was composed by a script** (!217,
  !229).
  The fixtures' pictures are 16 and 18 lines by about 125 columns, three
  frames side by side, and composition.md's gf180mcuD Miller drawing about
  250. Each was composed by a scratch script that puts strings at columns,
  as a gap's columns must meet the frames' rows on every line, and each
  draft was tried by a scratch binary that explains or draws a picture
  from a file on the fixtures' rows; of the edit tools, only `check` and
  the formatter served. The Miller OTA's pictures (!229), 31 lines by
  252 columns on gf180mcuD and 40 by 182 on sky130A, began as
  composition.md's drawings and were tried the same way, by a scratch
  binary that places the block's frames and parses, explains or draws a
  picture from a file, and four more that measured the drawn wells, pins,
  metal over the matched rows and size variants. This is the editing-tool
  direction's (!215's "A picture can't be edited structurally, ..."),
  which frames make wider, not another.
- **The framework tests pin `draw`'s completed orders**, which change
  whenever the gaps' derivation does (!189). Low: they are pinned at
  the blocks' `auto` gaps now. *Proposal:* a command that pins them
  again after a deliberate change, as `golden_update` does goldens.
- **The analysis tests pin result paths by hand** (`spec_check_test.bzl`
  and three BUILD files, !191). *Proposal:* generate the expected lists.
- **The edits test's helpers take one overlay, and one `expand` for
  every composition** (`pictures/testing.py`, !190, !213). The voltage
  divider's two pictures route rows of three and four units, so its
  test picks the rows from the units that the edited picture labels
  (`chain_of` in `voltage_divider_picture_test.py`); and as
  `picture_explain` explains the parameters of one library, each picture
  drawn at a variant's sizes takes a binary and an explain test of its
  own. *Proposal:* allow several overlays, and an `expand` per
  composition, as `symmetry` may be.
- **Explain doesn't mark a collector over a row's narrower fingers**
  (!192). It marks an access on a finger narrower than its row's widest
  whose landing nothing orders beyond the row ("on a finger narrower than
  the row's widest"), as the landing and a track there may stand inside
  the row's outline, as the folded cascode's tracks from MB6's and MB2's
  drains do; a collector whose contacts all stop short of the widest's,
  and whose track nothing orders beyond the row, may sink the same way,
  unmarked. *Proposal:* mark it too.
- **A finger doesn't say which diffusion its source and drain are**
  (!238). `fingers.Finger` gives the side of its channel that its source
  is on, and `fingers._beside` finds the diffusion on a side but returns
  its nets, so the electromigration check, which puts each finger's
  current into its source's and drain's diffusion, finds the shapes again
  with a copy of `_beside` (`electromigration._beside`), which must
  recognise them as fingers.py does. *Proposal:* a finger carries its
  source's and drain's diffusion shapes, as it carries its channel and
  its run.
- **Each check builds a block's spec from its files its own way**
  (!238). The symmetry test (`check._spec`), the electromigration test
  (`electromigration._spec`, a copy of it), the spec runner
  (`runner.run_spec`), the sweep and the children test each import the
  generator and the spec class by `module:name` with an `_import` of
  their own, parse the parameters, build the schematic and read the
  requirements (`requirements.read`). *Proposal:* one function that
  builds a block's spec from its references and files, which each calls.

## Tooling and iteration time

- **Nothing says what set a gap between frames** (!220). The frames'
  description gives each gap between them as placed and as stated, not
  which two shapes and which rule set it, so finding a fixture whose gap
  the rules at the frames' new heights widen took six probes: none of
  !217's cases does, as the capacitor's clearance (1630 nm on gf180mcuD)
  keeps the stage from the compensation at every height; one probe placed
  the frames with wider rows (`native.place_frames(at=...)`) and measured
  the gaps, another drew TOP's picture over blocks of other sizes, through
  resistors of 1 to 12 strips and capacitors whose least on GF180MCU is
  5 by 5 µm, with sky130A's resistors 0.35 µm wide whatever is asked,
  before WIDE showed it on both PDKs. WIDE's effect rests on a margin: on
  sky130A its second stage as placed first stops 0.33 µm short of the
  resistor's clearance by the envelopes that its test compares, about
  0.2 µm by the implant that the rules see (1.3 µm on gf180mcuD), so a
  change that grows the stage's first placement by that much leaves the
  case showing nothing, which its test then reports. *Proposal:* the
  frames' description names, for each gap between frames, the shapes and
  the rule that set it, as the room names its constraints, so that a test
  pins what set a gap rather than a margin.
- **Ledare's own fixtures have no goldens** (!220). Blocks and the
  framework tests' size variants have goldens, but nothing pins the
  drawings of `frame_cases.py`, `capacitor_cases.py` and the other picture
  fixtures, only the gaps and orders that a test asks for, so a change
  meant to leave them as they were has nothing to show that it did. !220
  showed its fixtures at step 5's pinned gaps unchanged by a scratch probe
  that hashed each case's drawn cell and description at four sets of
  gaps on both PDKs, run on the old code by checking `ic/` out at the old
  commit within the worktree, after a temporary commit of the work, and
  back. *Proposal:* a golden test of Ledare's fixtures' drawings, a golden
  per case and PDK, which `golden_update` updates as it does the blocks'.
- **A golden keeps each error in full, so a message's wording changes
  it** (!229, !230). Rebased onto main, the Miller OTA's size-variants
  golden changed twice in wording alone, !219's `Rows:` listing and
  !222's frame names, 7 of its 24 entries each time and every hash the
  same; each took a run with `--update` and a fixup of the commit that
  adds the golden. !230's "places in the rows", where the message said
  "in the plan", changed 30 entries of nine size-variants goldens.
  *Proposal:* the golden keeps an error's first paragraph, what can't
  hold, and leaves the placement's listing out.
- **A golden can't say that only the pins moved** (!234). It keeps one
  hash of the drawing, pins and shapes together, and counts of each
  (`golden.golden`), so a change of pins alone reads "the drawing
  differs, its facts don't", as a shape moved within the box would. The
  Miller OTA's inputs' pins, about 12.7 µm longer, read so on both PDKs,
  and showing that no shape moved took a `--dump` at each commit, the
  old code checked out after a temporary commit of the work, and a diff
  of the dumps. *Proposal:* a hash of the shapes and one of the pins,
  and the change says which differs.
- **gf180mcuD's renders draw no pins** (!234). The renders take the
  PDK's KLayout layer properties, and gf180mcu.lyp hides the pins'
  datatype (`Metal3_Label 42/10`, `visible` false, as for every metal),
  where sky130A.lyp shows `met3.pin - 70/16`. So a render of a change to
  pins alone, as the Miller OTA's inputs', is the same image on
  gf180mcuD before and after. *Proposal:* `render` shows the pin layers
  of the PDK's descriptor (`pin { layer datatype }`) whatever the layer
  properties say.
- **A render target's GDS isn't always in `bazel-bin`** (!234).
  writing_a_block.md, "Looking at a layout", zooms in by running
  `//ic/ledare/layout:render` on
  `bazel-bin/ic/blocks/<block>/<block>_<pdk>.gds` after building the
  block's render target, but where that build is a cache hit Bazel
  fetches only its PNG, the top-level output, and the GDS isn't there:
  after checking out main's Miller OTA picture and building its render
  targets, `bazel-bin/ic/blocks/miller_ota/miller_ota_gf180mcuD.gds`
  didn't exist until `:miller_ota_gf180mcuD_layout` was built.
  *Proposal:* the guide builds the `<block>_<pdk>_layout` target before
  rendering its GDS, or the render target takes `--window` itself.
- **Little describes a drawn layout, and nothing compares two runs'
  reports** (!189, !191, !193, !210, !213, !220). The rows' gaps and places are
  in `Layout.describe()`, a golden test's `--dump` writes each drawing's
  box and description, and `Drawn` keeps how many lowerings `draw` took
  and how long, and the symmetry report every mirror comparison with its
  limit, but nothing prints them together, and there is no diff of spec or
  symmetry reports. Three authors each spent about 2 hours on tools of
  their own, and !210's author five more scripts: a spec report keeps the
  worst of each expectation, so a range (the outputs' common mode as a
  fraction of each condition's supply) and a statistic's estimate under
  its bound came from its every measurement; and no report gives a net's
  coupling to its own mirror image, the outputs' to each other, which the
  symmetry test, comparing each net's coupling with its image's, has no
  row for, so it came from summing the extracted netlist's capacitors by
  net. The layout that a port replaces was measured again by checking its
  files out, every report a cache hit. The voltage divider's port (!213)
  wrote two more: its ratio's signed error at each condition came from
  every measurement, as a report keeps each expectation's worst margin,
  and from a sweep's report, which nests the spec's reports otherwise, by
  a second parser; the 9.6 Ω that failed a draft was found by reading the
  extracted netlist's resistors by hand (see "Where a pin stands on its
  net" under [Footguns](#footguns)). Nor does `Drawn` keep each placement
  of the rows: the room that the lowering found and the gaps that placing
  the rows or frames again drew, which differ where the rules at the new
  heights ask more than the room (`frame_cases.py`'s WIDE), so !220's
  probe wrapped `Layout._widened` to see them. *Proposal:* a `describe`
  binary over `Drawn`, each placement's room and gaps among it, and the
  dump, a report diff, and the coupling between mirror images in the
  symmetry report.
- **A sweep runs every test at every condition** (!188, !210):
  `Sweep.tests` and `--tests` select tests, but no sweep narrows the
  conditions; six variants took 15 to 80 minutes with every test. Nor
  does it reuse the simulations that `bazel test` cached: the
  resistor-load preamplifier's load sweep took 16 minutes for three
  lengths, three at once, one of them the parameter file's, whose every
  figure its spec's cached reports already had (!210). *Proposal:*
  conditions per sweep.
- **Gaps can't be swept** (!193): they are layout code now that the
  OTA's `routing_gaps_nm` is gone, and a sweep varies parameters. Each
  variant took a patched layout, 2 to 3 minutes. A gap between frames
  that a block's parameters state can be: the Miller OTA's
  `compensation_gap`, five values through extraction in 22 minutes
  (!229). *Proposal:* a layout override per variant, or a target that
  extracts coupling only.
- **Only a whole sweep draws another layout that a block keeps, and no
  variant** (!213, !215). A sweep takes `--layout=module:function` after
  its file (sweeps.md, "Things to know"), a layout generator in the
  block's library that lays out its schematic, which overrides the
  block's for every variant of the run, as the StrongARM's README measured
  its four tracks, and as a sweep of the voltage divider's authored
  construction at 3 + 1 and 1 + 2 drew and checked it through the whole
  spec (!215); but the sweep file can't name it, so a qualification
  record states it beside its command, and a variant, which runs its
  block's layout, can't select one. *Proposal:* a sweep file's field, or
  a variant's, naming another of the block's layout generators.
- **A comment in a block's Python reruns its spec's simulations** (!230).
  Bazel keys an action on its inputs' contents, and the actions that
  measure a block's spec run a tool that imports its generator
  (`--generator=ic.blocks.strongarm.strongarm:strongarm`), so every file
  of the block's code is in the tool's runfiles. !230 changed only
  comments and docstrings in five blocks' sources (`strongarm.py`,
  `strongarm_four_tracks_layout.py`, `folded_cascode_layout.py`,
  `ota_low_offset_layout.py`, `preamp_layout.py`), for the rows engine's
  deletion; for each of those blocks that reruns every
  measurement of its spec, before and after layout, and of its symmetry
  test (328 `LedarePlan` actions for the StrongARM), its layout action
  and the tests whose runfiles hold its code, the DRC and LVS of its
  alternative layouts among them (`strongarm_four_tracks_check_test`,
  which draws the layout itself), though nothing drawn or simulated
  changes. The layout action draws the same GDS, so the default layout's
  DRC, LVS and extraction, which take the GDS and the netlist, stay
  cached. A requirements file's comments cost nothing: the genrule that
  checks it writes the values without them, so what reads them is
  unchanged. *Proposal:* the measuring actions take the circuit, built
  from the block's code by an action of its own, as DRC, LVS and the
  extraction take the GDS, so that an edit that changes neither reruns
  only that action.
- **A change to how a spec check records its results reruns every block's
  planning** (!237). A check's report actions and its pool's planning run
  one program, `<check>_simulations_plan` (ic/ledare/spec/runner.py as a
  binary), so a change to the runner's recording, or to reports.py, which
  it imports, reruns every planning action of every block with a spec,
  though no request changes and no simulation reruns. Rewording one
  message in runner.py reran 348 `LedarePlan` actions of the five blocks
  that !237 tested, 320 of them the StrongARM's (16 batches over 5
  rounds, before and after layout on both PDKs): 1907 s of action time,
  at a load average of about 30, against 113 s for their 18 report
  actions. !237 keeps how the spec test and the datasheet read and print
  reports in reading.py, which the runner doesn't import, so a change to
  the test's output reruns only the tests; what the runner itself records
  still reruns planning. It is "A comment in a block's Python reruns its
  spec's simulations", above, for Ledare's own code; and the program's
  name says only that it plans. *Proposal:* planning in a program of its
  own, which imports what planning runs (the spec, its benches,
  preparation.py) but not how a check records its results, and the
  check's program named for it.
- **A check's action can be rerun only from its command line** (!237).
  To time a spec check's report action, or to step through a check in
  it, its arguments come from `bazel aquery --output=jsonproto
  'mnemonic(LedareSpecReport, <check>_report)'`, run in `bazel info
  execution_root`. Bazel's cached test times carry no load, and a
  profile's action times (`--profile`) include the sandbox and what ran
  beside it: the Miller OTA's sky130A check took 6.9 s in a build beside
  30 planning actions and 0.84 s alone. !237 compared main's runner with
  its own by running main's runner.py through a copy of the binary's
  runfiles. *Proposal:* a `bazel run` target per check that runs its
  report actions' commands in process and prints the test's log, each
  shard's time and the load average.
- **An edit to a PDK's descriptor reruns every block's layout checks**
  (!238). The descriptor's textproto is in the runfiles of each block's
  layout generator (`name_layout_generator` depends on
  `//ic/ledare/pdk:<pdk>_descriptor`) and of the spec runners, and LVS's
  and the extraction's tools depend on both PDKs
  (`//ic/ledare/layout:lvs` and `:extract`), so a change to any field,
  also `electromigration`, which only the electromigration test reads, or
  to a comment, draws every block's layout on the PDK again and reruns its
  spec checks, and every block's LVS and extraction on both PDKs, though
  nothing drawn changes. !238 changed both descriptors, and then
  sky130A's comment that cites its MIM plate's resistance. *Proposal:*
  the descriptor's sections in files of their own (`layout`,
  `simulation`, `electromigration`), each tool depending on those that it
  reads, and LVS's and the extraction's tools on their process's alone.
- **A sky130A session is almost all model loading** (!250). An
  electromigration pool's session on sky130A takes 7.7 s of CPU, of
  which ngspice spends 6.5 s loading the models, and a deck that
  simulates the operating point at three supplies, `alter`ing the supply
  between them, takes as long as one at one. A pool's action is one
  condition, so the check's 15 conditions a state load the models 30
  times: 3.9 minutes of CPU a state, 75 minutes for today's sky130A
  targets. Every spec's pool on sky130A pays the same per condition.
  *Planned:* electromigration.md's step 9, a session for a corner's
  supplies, and step 10, a sweep's DC currents simulated once, their
  gains to be measured after Ledare loads only a corner's section of a
  model library, an MR of its own.
- **What a pool's actions cost is in no report** (!250). Measuring the
  sky130A pools' CPU took the build event protocol's per-mnemonic
  metrics (`--experimental_record_metrics_for_all_mnemonics`, their
  `LedareSimulate` user and system time) and the execution log's wall
  time per action, one pool built at a time on a cold cache.
  *Proposal:* a line in simulations.md on how to measure a pool.
- **A pool plans every stage, also with nothing to simulate** (!238).
  `_pool` (spec/simulation.bzl) makes a planning action for each stage
  and one more, each importing the block's code and its PDK, and a
  merge after each, whatever the planner finds: the electromigration
  test's pool plans three times for a target that lists
  `no_electromigration_check`, which `ledare_block` knows when its BUILD
  file loads, as the symmetry test's does for a block without matched
  groups. *Proposal:* no pool, and no manifest in the test's arguments,
  for a target whose opt-out says that its check simulates nothing.
- **Spacing conflicts show only after a full draw** (!192): `expand`
  and explain lower nothing. One took 10 minutes to find.
  *Proposal:* check at `expand` the spacings that the contacts fix.
- **The edit tool runs only through Bazel** (!192), so it waits on
  Bazel's lock while tests run. *Proposal:* let `check` and `ruler`
  run without Bazel.
- **`lowering.py` is about 2,770 lines**, `_lower` about 1,140 of them
  (!188); a rebase conflicted in five places. *Proposal:* split the
  lowering into stages.
- **A solver action's start outweighs a session on gf180mcuD** (!249).
  Each session of a pool is an action of its own (`_solve` in
  ic/ledare/spec/simulation.bzl), most of whose time on gf180mcuD is the
  kernel's start, Python and its imports, not ngspice's, so the
  electromigration check's sessions cost several times the proposal's
  estimate (electromigration.md, step 3, gives the figures); on sky130A,
  whose sessions take about 7.7 s of CPU (step 4), the start doesn't
  matter, and loading the models does, which electromigration.md's
  steps 9 and 10 plan to cut. *Proposal:* if gf180mcuD's pools' cost
  comes to matter, a solver action that runs several of a stage's
  requests, trading a request's own cache entry for fewer starts.

## What works well

- Moving a spec check from its test into build actions (!237) changed
  nothing of the pools' rule: `spec_report` reads the LedareBlockInfo
  and SimulationsInfo that the pool does, and the reports, deterministic
  already, came out the same byte for byte as main's runner wrote them,
  so `cmp` checked the move on 18 checks of five blocks.
- `frame=` (!229) was a few lines in the expansion: the lowering already
  moved a correspondence's centre across with its contacts' frame
  (`$frame.<name>`), so each frame of the Miller OTA's and of
  frame_cases.py's PAIRS drew mirrored about its own axis at once.
- A picture's parse errors give the line and column and the fix, and
  an infeasible lowering's conflict lists exactly the constraints that
  can't all hold.
- `picture_explain`'s list of contacts makes rows of many fingers easy
  to read.
- `auto` gaps replaced finding gaps by trial and error, and shrank
  most cells by 10 to 40 %.
- One picture drew everything that the rows engine drew, on both
  PDKs, and the mirror bank's full symmetry could be stated with the
  tools there were.
- Deleting the rows engine's routing (!230), 33,600 lines of code and
  tests, changed no block's golden: its placement had been a target of
  its own (`:placement`) that imported nothing of the routing, so the
  routing went whole, and ty named every import of what went.
- The strict check of known mismatches caught rules that a port came
  to meet, and the goldens showed that a change moved no layout.
- `draw` fails in about a second, naming each constraint of a conflict
  by the picture's line and column, and `expand` checks a `clear` before
  any lowering: each of the resistor-load preamplifier's three failed
  drafts took one try to fix, and its quad's matching was settled before
  DRC, LVS or extraction (!210).
- Building only the extracted netlist (`:<block>_<pdk>_extracted.spice`,
  seconds after a draw) and summing its coupling by net was the quick
  loop for comparing drafts, where the spec after layout took 7 to 11
  minutes; the bandwidth then moved as the outputs' coupling to each
  other said it would (!210).
- Rows of resistors (!209) went into a real block's placement and
  picture as pictures.md describes them, the loads one row on the axis
  (!210).
- A sweep's figures for the parameter file's variant are the spec's own
  to the last digit, so a README's tables can mix the two (!210).
- A row of resistors alone went into a block as pictures.md describes it
  (!213): each of the voltage divider's pictures draws in one lowering,
  in about 10 ms, completing no order, and passed DRC and LVS on both
  PDKs on its first draw; its labels' lines are checked against
  `flipped` before any lowering.
- A layout kept beside a picture was cheap to keep checked (!213): the
  double tail's precedent gave the voltage divider's authored
  construction its shape, `layout_golden_test` with a variant's
  parameters library pins it at the even chain too, and its goldens,
  carrying the old hashes, showed that moving it drew the same.
- Explain's notes say what a bare `@` exports, and its contacts list a
  row of resistors' terminals since !213, as !210's item
  "Explain lists no resistor row's terminals", removed here, asked; the
  same change has `Expansion.where()` locate a terminal's pin, so that
  an error that names one gives its cell.
- Rows of resistors' machinery took a second kind of passive row
  (!216): `stacking` stacked the capacitor's drawing and ended the wells
  at it unchanged; explain's contacts, the lowering's pads held in a
  terminal (`_held`) and the edit tools needed no change, and the labels
  a branch each in `_terminal`, `_terminals` and `_check_rows` for what
  differs (any line, no rail, no via from below or on terminal b); every
  edit of the fixtures' pictures that the tools accept kept the routing
  (77 and 66 on each PDK).
- Both of `capacitor_cases.py`'s fixtures drew from their first
  pictures, in one or two lowerings, and passed DRC and LVS on both PDKs
  on their first check, in about 2.5 s a PDK (!216).
- `spacing.obstacles_of` already knew a bottom plate's space and that
  nothing joins it, so the proof keeps it in a dozen lines, and a
  lowering that omits a row's own space fails rather than drawing what
  DRC refuses (!216).
- Native placement of one frame took frames unchanged (!217):
  `place_frames` places each frame by `native._place`, moves it and
  merges them, and the lowering's pinned `$row.<name>`, which
  `Constraints.add` substitutes away, took `$frame.<name>` alike; every
  block's golden and every picture test passed unchanged.
- Both of `frame_cases.py`'s fixtures drew in 3 to 9 lowerings, 0.2 to
  0.6 s, their rows' gaps derived within each frame, and passed DRC and
  LVS on both PDKs on their first check, in about 4 s a PDK (!217).
- Freeing the gaps between frames took the room nothing new (!220):
  step 5's already freed each frame across, each gap at least as placed,
  so the gaps that the layout lets widen are only no longer held; and
  placing the frames again with the room's gaps as least values drew each
  fixture after one or two placements, every free gap only growing, so
  that they can't cycle. Every block's golden, every picture test and the
  fixtures at step 5's pinned gaps drew as before.
- `lower` alone, given the orders that `draw` completed, derived the same
  gaps between rows and frames as `draw` on every fixture (a probe), so
  the two widening loops agree; and ty caught the one test that compared
  a gap between frames, an `int | AtLeast` since !220, with an int, when
  the change was split into commits that each pass (!220).
- The error's room named the remedy at the first narrow gap (!217): TOP's
  second gap pinned at 1000 nm, too narrow for out's column beside the
  capacitor's plate, failed with "frames second to compensation 1725 nm
  (placed 1630, pinned)", and stated so, drew.
- The edits check found what the move tool let change (!217): its first
  run on the fixtures named moves of a column into another frame's
  columns, which turned orders by line into orders left to right, and
  swaps that took a label into another frame's rows, before any review;
  the tool refuses them since.
- The symmetry test's same drops found where a draft of the current DAC
  ran its reference current through a row's gates' feed, which put M0's
  gates 95 µV below M2's on sky130A, past the 65 µV limit, as no
  geometric check could (!206).
- Moving each spec's operating point to a decorated method of another
  name changed no symmetry result (!233): the pools' simulations are
  keyed by their requests, the typical states built the same
  testbenches, and all 49 block symmetry tests' reports were
  byte-identical to main's but for the drops' `not_checked` text in the
  StrongARM's and the double tail's; the 142 symmetry, children and two
  packages' tests ran in 130 s. ty checked each state's signature
  through the decorator's type (a state without `condition`, or
  returning `Block | None`, is an `invalid-argument-type` error), and
  the refusal, a keyword of the class statement, through
  `__init_subclass__`'s (a misspelt one is `unknown-argument`, a number
  `invalid-argument-type`).
- Folding the Miller OTA's passive-corner spec, which derived from its
  spec, into the spec added no simulation (!233): `test_output_swing`
  already declared `open_loop` at both ends of the output's range, whose
  AC analysis gives the phase margin as well as the gain, so the spec
  tests on both PDKs, before and after layout, reran in seconds from
  cached simulations, 90 measurements more each.
- The electromigration test's program simulates its states itself when
  given no pool (`simulated`, as a sweep does), so what a sweep's variant
  spends on `em` was measured by running the test's arguments without the
  pool's (!250): 54 s and 3.3 minutes of CPU for a block of one state on
  sky130A at four workers.
- A new check's simulations fit the pools as they are (!238): the
  electromigration test's pool is a rule of a few lines over `_pool`, and
  its measurement a `Bench` of two stages, the operating point and the
  devices held at its voltages, with `operating_point`'s functions, as
  the symmetry test's calibration; `Catalog.for_bench` keyed it, and the
  test reads it as the symmetry test reads its own.

## Refuted

- *A drawn schematic can't declare a port that nothing connects:* a
  lone `[name]` label declares it.
- *The edits test cuts off its pinned summary:* it appends the whole
  summary; only unittest's own diff is cut.
- *A spec check draws the layout twice:* `LayoutGenerator` draws it
  once a process.
- *`Layout.side_by_side` can overlap two cells' n+ and p+, which
  `spacing.clearance` keeps no space between* (!217, refuted in its
  review): it places each cell beside the box of those before it,
  implants included (`Cell.bbox`), before it moves it by the clearance,
  and the rows engine's `Beside` started at the box too. Only
  `place_frames` starts a frame at the one before's envelope, which leaves
  the rows' implants out, so it keeps n+ and p+ apart itself
  (`native._IMPLANTS`), where on gf180mcuD they would overlap by up to
  0.11 µm, and on sky130A by none; defensive, as no frames tried are
  placed by it.
