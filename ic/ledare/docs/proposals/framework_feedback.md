# Proposal: what building blocks taught us about Ledare

Status: a list, not one design. When an item is done, remove it here and
record any decision in [decisions/](../decisions/); git keeps this list's
history.

## Functionality gaps

- **MP.13 is no rule of its own** (G5). GF180MCU's MP.13, "Matched pair
  devices shall have same well (either both Nwell or both Pwell)
  underneath", is held of a group of transistors by the validation's one
  polarity, and of a group of resistors inside the matching test's "unit
  devices": an n-well under every strip or under none, none across an
  edge. So a block that lists "R1/R2: unit devices" for its heads' cuts
  would let a later change of the well under one strip pass unseen, and
  no group can ask for the one without the other, which decisions 18 and
  20 of proposals/done/signoff.md refused for G.MIM and MP.9. A rule of
  its own needs an intent of its own, which is block-facing API, so it
  waits for the user. *Proposal:* a geometric intent `SameWell`
  (`SAME_WELL`), its rule "same well", every unit of every member in an
  n-well or in none, none across an edge (a finger's channel as a
  strip's body; it doesn't apply to a plate), in `MINIMAL` and so in
  every preset, as MP.13 is no technique but a condition of any matched
  pair. As intents are part of a module's content, that renames every
  module with a matched group and reruns every simulation of those
  blocks, the cost that the user accepted for `NoMimAbove` and
  `NonMinimumSize`; in `MODERATE` and up alone it would rename the
  moderate and precise groups' modules only, and leave minimal groups'
  wells unheld.

- **The lowering keeps no via's pads off a matched strip** (G5). Its
  `same_metal` solve keeps metal off a transistor group's gates, or
  covers each member alike, but nothing keeps a via that lands on a
  resistor's head from standing over that resistor's strip. On sky130A,
  out's via on the voltage divider's R1, where the picture's column
  rises from the joint of R1's and R2's upper heads, stands 0.32 µm over
  R1's strip on m2 and m3, 1.66 % of its area, and R0's and R2's none,
  so the units' group falls short of the matching test's same metal,
  which the block lists. *Proposal:* let the lowering hold a matched
  strip's body as it holds a matched group's gates, keeping a via that
  lands on its head beyond the body, or covering every member alike.
- **A row's one contact makes its whole net single, every via of it
  included** (!388). A dummy switch half as wide as a narrow switch has an
  outer terminal too narrow for two contacts: the double tail's MD3 and
  MD4, 0.5 µm wide, hold one contact on gf180mcuD and one mcon on
  sky130A. A statement names the routing's vias (`at`) but not a row's
  contacts, which are no routing objects (decisions/blocks.md, "A
  block's parameters state the nets whose connections keep single cuts,
  ..."), so `fn` and `fp` are stated whole, and the lowering then makes
  no room for a second cut at any of their vias: 5 `via1`s and 3 `via2`s
  a side keep one cut on both PDKs, where with the room 2 `via1`s did.
  *Proposal:* let `at` name a row's terminal contacts (`precharge.MD3.sd`,
  say), as it names a picture's vias, so that a net keeps one cut where
  its row can hold no more and two at every via.
- **A named via keeps every cut layer of its stack at one cut** (!400).
  `single_cuts`'s `at` names a via, and the lowering makes no room at any
  of its cut layers, where at a via that no statement names it makes room
  layer by layer. The Miller OTA's `rz.RZ.b.landing` on gf180mcuD stacks
  `via1` to `via4` onto the compensation resistor's pin: with `n`
  unstated, only its `via1` keeps one cut ("a second cut's pad fits its
  pin's window neither way") and `via2` to `via4` take two; named, all
  four keep one, the same four that `n` stated whole accepts, so stating
  `n` by its via gains nothing (the per-via survey behind !400).
  *Proposal:* let `at` name a via's cut layer (`rz.RZ.b.landing:via1`,
  say), so that a statement accepts the layer that can't take two and
  the lowering makes room at the others.
- **Nothing lists which vias of a net stated whole would keep one cut
  without the statement** (!400). Restating a net by its vias needs, for
  each via of the net, whether it keeps one cut with the statement
  removed, and why; `Layout._cuts_kept` gives the lowering's reasons by
  mirror group, one name each, for the vias that it tried, and nothing
  says which via's second cut costs what a statement's reason gives. The
  per-via survey drew each layout with statements removed and matched
  each single cut to the routing via that drew it through the lowering's
  owners, a scratch probe. The divider's sky130A statement blamed "the
  body's landing" for the cell's 93.27 µm²; named, that landing
  (`chain.landing`) leaves the cell at 93.27 µm², and only
  `via.S.chain+4`, where the rail's `m2` feed meets `vss`'s strap, keeps
  it at 92.68 µm². *Proposal:* a binary beside `picture_explain` that
  draws a block's layout with a statement removed and lists each via of
  its nets that keeps one cut, by the name that `at` takes, with its
  cuts' layers, its mirror images and the lowering's reason.
- **The symmetry test doesn't compare mirror images' junctions** (!386).
  It compares the wiring's capacitances and resistances through the
  mirror map, not the devices' source and drain areas and perimeters,
  which Magic computes and the models turn into junction capacitance. So
  when Magic gave the StrongARM's tied dummy switches one side's
  diffusion each, a different side in each half, `outp` with 0.22 µm²
  more junction than `outn` on gf180mcuD, the symmetry test passed, and
  only the post-layout spec found the 7.1 mV systematic offset that it
  gave, after layout and simulation, in its systematic offset test's 30
  conditions. *Proposal:* compare the junction area and perimeter on
  each node with its mirror node's, as a pair's parasitics are compared
  (not a device's `as` with its image's: a symmetric device's source and
  drain are labels), so that an extraction or a layout that loads one
  side's junctions more fails where the asymmetry is, before the spec.
- **The electromigration mesh's figures move by up to 2.7 % when halved**
  (!330). Halved, the bounds move 14 of today's 473 worst figures at 0.1
  of their limit or more by more than 1 %, 12 of them up, so that the
  bound mostly under-reports: the resistor preamplifier's `vss` `m1` on
  sky130A by 2.7 %, which its straps' `m3` refined alone moves nearly as
  much and which halving again moves by less than 0.1 %, and the folded
  cascode's `vss` `m1` by 2.5 %, which on one grid for a layer moved by
  2.4 and then 1.7 % at each halving down to a quarter, at least 4 % from
  the bound and still moving, two thirds of its first move its straps'
  `m3`'s. Each is a loop whose split rests on how the bound resolves a
  landing on a strap. Against the limit, every figure moves by at most
  0.015 of it. Half the least width as the bound left one figure over 1 %
  on one grid, at 1.5 times the time; a pin's exits as squares of its
  width rather than points moved the folded cascode's by nothing.
  *Proposal:* refine a piece's mesh where a cut lands on a strap, rather
  than the whole layer, and remeasure the halving.
- **What the kept layouts' macros needed has no caller** (!316, !321).
  With `parameters_library` gone, and merged_parameters.py's `--sizes-of`
  with it (!321), `parameters.variant_origin` still takes its `variant`
  flag, for parameters at other sizes, which no caller passes. It stays,
  as an edit of parameters.py reruns every action of every block's code,
  every spec check's and pool's planning among them. *Proposal:* remove it
  with the next change that reruns those actions anyway.
- **A variant's checks before layout repeat its block's simulations where
  only its layout differs** (!316). The StrongARM's four tracks place the
  block's circuit, so their spec before layout simulates what the block's
  does, but in pools of their own, whose solver actions' outputs are the
  variant's: 1344 s of action time on both PDKs, with sixteen planning
  batches a stage, for results that the block's pools hold (its area and
  its cells' places, which a test reads, differ). *Proposal:* solver
  results shared across pools by their requests' content, or a variant
  that states that its checks before layout are its block's.
- **Two shapes of one net at one x that `draw` can't order** (!206, !215;
  gap 18 in [routing_pictures.md](routing_pictures.md)). Where the proof
  lacks them apart, `draw` adds only the order that `Expansion.relate` finds
  from the two objects' extents in the picture, and an access's escape has
  none (only a collector's escapes take their collector's); so `draw`
  raises, whatever order the picture draws them in. (The notch that the
  lowering fills at a gate's access had none either; a lack of a fill's
  proof now names the objects whose shapes it joins, there the access's
  landing.) Met in the preamplifier, and
  again in the current DAC, whose M0 drains, accessed below their rows with
  the gates accessed above at one x, cost two drafts; and in the
  resistor-load preamplifier (!210), whose reference drain, joined
  (`ref.sd↕`) to the replica's source facing it, which a collector takes
  too, the proof lacks apart from the collector's via on that contact, which
  a stub to the via replaced. The Miller OTA (!229) met it where M8's
  gates' access and its drain's escape shared `ibias` at x = 0. Joining
  M8's drain to its gates in the row (`ibias.sd+g`) left the same lack
  between the gates' access and the diode bus at some sizes and gaps:
  after !268's bottom-rail alignment, gf180mcuD needed
  `at_least(825)`, not 800. An unproven pair widens no gap, so whether
  the proof holds can depend on a gap that other routing sets.
  Where `_completions` adds no order, `draw`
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
- **A row's straps to its rail aren't on the lines between them** (!268).
  With the Miller OTA's second stage's top rail 2.4 µm above the core's,
  `vdd`'s step from a landing beyond the core's top bracket stands on the
  core's top rail's line, which in the second stage's columns is a
  channel line between its top rail and M7's row, crossed by M7's
  straps to the rail. Drawn right of `vss`'s strap W, nothing ordered the
  landing against those straps, which the picture draws no place for,
  and the proof lacked them apart (`top.landing.3` and
  `source_0.vdd.sd.strap`); left of W, on `m3`, W's order against the
  second stage's rows holds it, at 0.33 µm of width. *Proposal:* a row's
  straps to a rail count as the row's on the lines between them, so that
  what faces them there is ordered against the row.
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
- **A parent's `connect` across a block needs a free `m4` lane below the
  edge that its pins reach, which the block's own metal can take**
  (!229, !234, !293). The Miller OTA's inputs' and `ibias`'s pins reach
  its top edge, the inputs' from their gates (`↕`), but on sky130A its
  compensation's `m4` stands just below it, CC's `n` plate to
  y = 29.965 µm and `out`'s `m4` column to 30.165 µm, which left
  0.305 µm below the edge at 30.47 µm, less than an `m4` wire and its
  spacing (0.3 µm each). So `Layout.connect` in a parent whose port is
  the net, whose trunk crosses the cell, refused all three ("no room for
  a wire of inp across the blocks", in !234's review); a trunk that ends
  at the pin, from a block placed to the left, joined them, and on
  gf180mcuD a trunk across the cell joins all three. Such a parent drew
  its own route on sky130A, until !293's well tap between the tail and
  the pair stood the cell 0.57 µm taller: the edge at 31.04 µm, 0.875 µm
  above `out`'s column, and a scratch parent's trunk joins all three at
  y = 30.63 µm. Nothing noticed that: no test places the Miller OTA in a
  parent, as no block uses it, so only a probe found it, and a block's
  change that took the room away would go as unseen. *Proposal:*
  `connect` runs a trunk past the edge that every pin it joins reaches,
  outside the cells, or a block keeps an `m4` lane free below an edge
  where its schematic says that a parent joins its ports; and a
  framework test that places each block whose schematic names an edge
  for its ports in a parent and joins them with `connect`, pinning which
  join, so that a change to the room at a block's edge shows in review.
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
- **A width sizes only `m2` and up** (!250, !258, !264), so a current on
  an `m1` run can't be widened: `m1` segments keep their least width
  (routing.md, "Wire widths"). Two blocks' resistors fell short so, and
  their pictures drew the runs again on `m2`, from landings on the heads:
  the voltage
  divider's chain on gf180mcuD (!258), its `m1` at 1.99 of its limit, and
  the resistor-load preamplifier's loads on sky130A (!264), whose `vdd`
  run, 0.14 µm, carried 1.08 and the one `via1` where it landed 1.45, and,
  with the inputs held apart, each output's run 1.04 and its `via1` 1.40.
  At the time, a via landing on a terminal had one cut, so each took two
  landings on each head, one each side of its label, which then stands
  between them: the divider's cuts carry 0.72 of their limit, where one would carry
  1.42, and the preamplifier's 0.71 and 0.75, where one would carry 1.40.
  A cell holds one glyph, so a run through a terminal's line can't pass
  over its label: the divider's chain and the preamplifier's `vdd` join
  each head's two landings by an overlay (the divider a second where they
  rise to `m3`; the edit check composed one overlay until !257), and the
  preamplifier's outputs, which a width can't size without sizing their
  crossings and their tracks over the quad too, as it names nets and
  layers, take two runs at `m2`'s least width, one from each landing, on
  two more lines of the loads' row, the second a line clear of the upper
  terminals' landings, as the parser refuses a bend beside a via ("two
  vias touch"). Neither block lists a shortfall now. *Proposal:* a run of
  `m2` or above in the base picture passes a passive terminal's label
  between two landings, joining them, as a run passes a crossing: `•R1.a•`
  on a run is one wire over the terminal, landed on at both ends, and no
  overlay is needed; and a width that sizes a named net's
  `m1` runs where they aren't a row's contacts' lanes, for a run that
  can't move to `m2`. Terminal landings now fill the available first-cut
  room (`lowering._contact_cuts`); the two blocks still draw their two
  landings and overlays.
- **A spec fixes its Monte Carlo sample count** (`MonteCarlo(bench,
  samples)` in `@spec`, !192). No sweep or command line can scale it,
  so an 800-sample comparison took scratch code. *Proposal:* a sweep
  option that scales every Monte Carlo bench's samples.
- **Nothing checks a PDK descriptor against its deck's rules** (!188).
  GF180's rule for large via arrays was missing until !188.
  `tech_test.py` checks that each descriptor has the rules that the
  layout code looks up, and pins a few values from the manuals, but
  reads no deck. PDK conformance tests check simulation, and sign-off
  conformance checks hazard fixtures against the descriptor's deck
  answers; neither compares the descriptor's geometric rule values with
  the deck's.
  *Proposal:* a test per descriptor that compares the rules it states
  with the deck's.
- **A parent's test doesn't read a child's own electromigration
  figures** (!256, !277). A parent's check measures its children's cells
  in it flat, and doesn't compare a wire in a child's cell with the
  child's own figure, as the matching test's rule compares a placed
  block's quantities ("by as much"). So every shortfall that it finds is
  the parent's, which lists it, in a child's cell too, though the
  child's own test may list it as well: the report only marks it
  (`inner`). The check is an action that writes its report since !277,
  `name_<pdk>_electromigration_report`, which another target can read,
  and its action names the child whose cell holds a wire
  (`WireCurrent.child`). *Proposal:* a parent's test that reads its
  children's reports beside its own and credits a shortfall to a child
  that finds it by as much.
- **The rows can't draw GF180MCU's narrowest transistor** (!279). A
  finger is at least as wide as a contact and the diffusion's enclosure
  of it on both ends, 0.36 µm on gf180mcuD (`mos._contact_column`), where
  the PDK allows 0.22 µm. So the sign-off conformance suite's least gate
  is the least that Ledare draws, 0.36 by 0.28 µm, and no block can ask
  for a narrower switch or a smaller gate. *Proposal:* a finger narrower
  than its contacts, its diffusion widened where they are (a dog bone).
- **A spec can't measure the extraction without simulating** (!281). A
  fixture of a listed post-layout shortfall needs an expectation that
  falls short after layout alone, and the spec measures nothing of the
  extracted netlist without a bench: `layout_size` is the same before and
  after layout, and `coupling` reads extracted capacitances only between
  nets that the schematic classifies. So the unfinished block and the
  variant `sized_unfinished` ask whether the block under test is the
  extracted netlist (`Block.schematic`), which tests the listing but no
  layout. *Proposal:* `Spec.wiring_capacitance(net)`, a net's extracted
  capacitance to all others, 0 before layout, which a fixture, and a
  block's own estimate of a load, could read.
- **A use's supplies are fractions of the core class's alone** (!282).
  `Lifetime.supply_scales` scales the nominal supply of the condition's
  `supply_class`, which is `core` for every condition, as nothing states
  another. So a block with a domain of another class, 5 V devices beside
  1.8 V ones, can't state that domain's supplies, and the voltage check's
  part 1 holds every class of its devices to the core class's highest
  supply, which bounds no node of the other domain. No block has one
  today. *Proposal:* a use's lifetime states each supply's class and
  scales, its benches drive each from its own, and part 1 takes each
  domain's highest.

- **A bench can place another block only as a child of the block's
  parameters** (!285). A bench that drives a comparator's clock from the
  buffer, a gate in place of the driver that no use states, must place a
  cell that the buffer's own suite checks, which the children test allows
  only at a child's parameters: so the clock's driver would be a
  `BufferParameters` field of the comparator's parameters, named in its
  `children`, which a sweep would vary as a size of the comparator, and
  which would bring the buffer's code into every one of the comparator's
  actions, its layout, DRC and LVS among them, and the DAC comparator's,
  for a stimulus of its activities alone. Step 7a kept the comparators'
  clocks' ideal edges for this, and left the choice to the user.
  *Proposal:* a block's stimuli, `stimuli = {"clock_driver":
  "//ic/blocks/buffer"}` beside `children`, whose built parameters the
  spec gets apart from the block's, which the children test accepts in the
  benches alone, and whose code only the spec's actions and the pools
  load.
- **A well's net isn't in the cell** (!290). `Shape.net` is "" for wells,
  implants and markers, so the high-voltage wells' check, which holds a
  well by its net's voltage, finds the net from the taps in the well, as
  connectivity.py's `_ties` does to find shorts through a well, each by
  the layer names "tap" and "nwell" that both descriptors happen to use;
  and a well that no tap ties is the check's error, where LVS would name
  its devices' bodies. The matching check's well distances read the wells'
  edges alone. *Proposal:* `finish` gives each well the net that its taps
  tie it to, which `_ties` already computes, so that a check reads a
  well's net as it reads a wire's.
- **The edits check misses an order that a row's bracket implies**
  (!294). With the StrongARM's columns of `vss` on `m3`, beyond the
  pair's bracket, the picture test's edits check reports a line inserted
  between `vss2` and the pair (`insert_lines 23`) as changing the
  routing: it gains `left_to_right(wire.C10.vss2-vss,
  wire.A.latch+1-pair)` on `m3`. Yet that line draws the same cell on
  both PDKs, and `draw` completes no order on the columns of `vss` on
  either layer (the review's probe). On the only lines where both
  columns stand, `vss2`'s and the pair's, the pair's bracket is between
  them: the expansion orders each against the row, and an order against
  a row keeps only the row's own layers, though it keeps the item's other
  shapes on their side of it, so `_implied`
  (`routing/pictures/testing.py`), which follows a chain of orders a
  layer at a time, finds no `m3` path through the row's bound. The block
  draws the columns on `m2` instead, which shares no layer with A's
  column. That costs each input 30 to 31 aF and the clock 42 (gf180mcuD)
  and 60 aF (sky130A) more coupling to `vss`, 1.8 and 4.2 % more,
  and nothing of the clock's coupling into each output (518.2 aF either
  way on gf180mcuD, against its 520 aF ceiling). *Proposal:* the
  expansion states the order between items either side of a bracket on
  the layers that they share; or `_implied` counts a chain through a
  row's bound on every layer, as the row's order keeps an item wholly on
  its side. Then the columns go back to `m3`.
- **A picture's via shows only the layers of the runs that it joins**
  (!298). A landing on a rail, or a via at a contact, reaches down to
  `m1` in the cell, but its node in the picture has only its column's
  layer, so a statement's check that reads the picture (`statements._width`
  through `_metal`) can't tell on which layers a net has its vias' pads.
  The width's check refused a named layer on which a net had no run, as
  the only way to refuse one where it had no metal at all; !298 left that
  to `finish`, which reads the cell, so the picture's explain says such a
  width holds where only the drawn cell says whether it sizes anything.
  *Proposal:* the expansion gives each via the layers of its stack, from
  the contact's or the rail's `m1`, which the statements' checks and
  explain read.

- **A landing's stacked pads stand across the rail** (!296). The power
  switch's W, the column of `vdd` that joins the tap rows beyond its rows'
  gates to the rail between them, carries no current. At the net's width,
  1.5 µm on `m3`, its ends were the cell's top and bottom edges: 0.97 µm
  of sky130A's height and 0.82 µm of gf180mcuD's, about two fifths and a
  third of what the tap rows cost then, and `layers=` couldn't leave it
  out, as it refused `m2` for `vdd`, whose only `m2` is its landings'
  pads. With !298 it is on `m4` at its least
  (decisions/authored_routing.md, "A picture's width names the metals that
  it sizes (`layers=`), and a metal where a net has only its vias' pads;
  ..."), which saves 0.75 and 0.82 µm; but on sky130A each landing's `m3`
  pad, 0.33 µm wide and 0.75 µm tall to hold its area, stands across the
  tap row's rail and 0.11 µm beyond its well, so the two still set 0.22 µm
  of the cell's height, 6.8 µm². *Proposal:* the lowering lays a landing's
  pads along the rail that it lands on where their area makes them longer
  than a cut's, as the rail is there to hold them; it would move other
  blocks' landings too, and their cells.
- **A tap row that holds a row alone as placed gives the lowering only its
  own reach** (!296). `taps.holds` takes the one tap row's L − t − d where
  it holds a row alone, though the tap row on the row's other side would
  allow the two together more, max(L − t − F, 2(L − t) − S). The power
  switch's `vdd_lower`, at its least gap below its row as placed, holds it
  alone, so at 6 µm the lowering could widen that gap by 0.322 µm; a
  landing of `vdd`'s column there, beside the gate contact's via, needed
  15 nm more, and the cell didn't draw, where with `mid` above the row the
  two together would allow at most about 3.7 µm, `vdd_lower`'s and `mid`'s
  contacts being about 8.3 µm apart. A column of its own, W, drew instead,
  and lower. *Proposal:* where one tap row holds a row alone, the reach
  also admits the pair's, as a disjunction that the lowering resolves, or
  the pair's alone when the one's contradicts the routing.
- **A test's sizes of a block that no target declares have no sign-off
  test** (!300). The buffer's range of second stages in
  `buffer_layout_test` (the 0.5 and 5.1 times stages, and the buffers
  that place them) is held to 6 µm by the rows' placement check alone, and
  nothing holds a tap that isn't a row's. A layout that a block keeps is a
  variant's now, with every check (decisions/blocks.md, "A block is its
  schematic, bench and spec, ..."). A range's ends as targets aren't
  small (!321): a variant of the buffer can't set its stages, which its
  children fill in, so each end would be a target of the buffer's code
  with children of its own and an inverter variant at its stage's sizes,
  each with requirements for a use that nobody has, and a whole suite;
  and at 4.95 times on gf180mcuD the stage falls short of `tap_contacts`,
  2.793 % against more than 3 % (!311's probe), which only a choice of
  the range, or of the stage's well tap, settles (decisions/blocks.md,
  "The inverter's signal pins reach its top edge, ..."). *Proposal:* the
  sign-off checks of the sizes that a decision promises, such as a
  range's ends.
- **A fact that no netlist reads renames its module, as a rule added to a
  matching level and a port's complement do** (!301, !304, !403). A preset
  expands into its geometric intents before the module is hashed
  (decisions.md, "Schematic intents combine additively before hashing"),
  so G.MIM's intent, `NO_MIM_ABOVE`, which the moderate and precise
  presets include since step 8b-1, gave every module with such a group a
  new name: every golden of those blocks moved, by its drawing alone, and
  5,476 simulations reran, 5.1 h of action time, 16 min on a 32-way
  machine, for a rule that finds nothing in any block. MP.9's,
  `NON_MINIMUM_SIZE`, did it again in 8b-4: 5,603 simulations, 5.08 h,
  15.8 min, with the Miller OTA's lengthened pair's. !301 first brought
  G.MIM's rule with the same metal's intent to spare it, which the user
  rejected (proposals/done/signoff.md, decision 18). A port's complement
  does it too (!403): stating clk's complement beside clkb's renamed the
  double tail's module, so its 1,192 simulations, 4,274 s of action time,
  ran again, for decks that differ from main's by the module's name alone.
  *Proposal:* a group states its preset by name and version, which the
  checkers expand, so that a rule added to a level reruns the matching
  checks alone; or intents, and ports' edges and complements, which no
  netlist reads, kept out of a module's hash.
- **A conflict of the same metal's choices that no one choice shows is the
  solver's to narrow, to its budget's end** (!320). Before its solve, the
  lowering propagates the choices that keep metal off a matched group's
  gates over the differences, an option that they rule out left out and a
  choice left one option taking it, which finds a choice that no option
  holds at once, with each option's rows and what rules each out: the
  StrongARM's clock column on sky130A, 9 lines in 0.3 s. Where no choice
  is left without an option, the solver narrows the conflict by deletion,
  every choice's binaries among the rows, and the room between the rows,
  which since !320's review replays every choice whole, solves them again:
  the mirror bank's refusal, whose ground collectors run along its rows
  and whose outputs' vias stand over its gates either side of the axis,
  took 172 s and 177 CPU s on sky130A and 156 s and 177 CPU s on
  gf180mcuD, the solver's 60 CPU s budget running out with 636 of 1625 and
  239 of 1325 rows left (before the review's fix, 81.5 s on sky130A for
  83 lines, and on gf180mcuD 112.7 s, the budget out with 282 rows left,
  or, at a load of 2 to 10, 76.5 s and 128 CPU s for 176 lines: the
  figures depend on the machine and its load). Propagating over the mirror
  images' sums too, by each variable's least and greatest (tried for
  !320's sequel, not kept), rules out none of the bank's 392 options
  beyond the 264 that the differences do: its conflict is combinatorial,
  several per-gate choices of its outputs' vias, joined by mirror images
  and half turns, none forced alone. Replaying whole, for the room, only
  the choices whose options relate a y (weighed for !324, not built) isn't
  sound where a choice relates both: one side of each gate, left, right,
  below or above, ties its x options to its y ones by its binaries' sum,
  so a choice of x alone can rule out another's x options and leave it a y
  one, which the room then needs. Nor would it shorten the bank's refusal,
  whose choices all relate a y: on gf180mcuD 46 of its 52 one side of each
  gate and 6 below or above its rows, on sky130A 106 and 6 of 112.
  *Proposal:* probe each option, taking it and propagating, or search,
  either at a cost not yet measured.
- **Where the differences contradict as the rows stand, the room leaves
  the same metal out** (!320; by reading, not measured). The lowering
  finds the shapes that could cover a matched group's gates, and the
  options of each, by the differences, which a positive cycle leaves
  without an answer, so it then states no choice, and the room that the
  error asks for is the least for the rest: the rows are placed again
  there, and the next lowering, which states the choices, may need more
  room, and a lowering more. Equal coverage's shares (!324) the room
  leaves out always, as `Constraints.transient` states them for the solve
  alone, so a refusal of the shares that more room would lift reports the
  room that the rest needs. *Proposal:* for the room alone, the choices of
  every shape that its extent could stand over a gate, found without the
  differences; and the shares' rows made again on the freed rows.
- **A tap row draws one row of contacts** (!301). GF180MCU's LU.7 holds a
  region's tap contacts against its channels' area, which grows with a
  row's width as well as its length, where a tap's contacts grow with its
  length alone: the Miller OTA's second stage, M7's two rows of 72 µm²
  each, needed a third well tap row, a band in its picture with a landing
  of `vdd`'s strap, which re-pinned its framework test, and 1.07 µm of
  height, where a second row of contacts in the taps above and below
  would have taken about 0.94 µm and no edit of the picture. *Proposal:*
  `tap(..., contact_rows=n)`, n rows of contacts in one tap row, which
  `rail_width` and the tap distance read as one.
- **A strap stack's cuts are drawn before its straps take their extents**
  (!303). `_strap_stack` (mos.py) puts the cuts between two strap layers
  in the pad over the contacts below, and `tap_row` then runs each strap
  from end to end of the tap, so a tap one contact long kept one mcon in
  strips 0.68 µm long, with room for two, which SKY130's x.18 asks for;
  and a long tap's strips kept one or two fewer than fit, in three blocks.
  8b-2 refills a tap's (`_strip_cuts`). The rows' sources, drains and gate
  heads draw their stacks the same way, at the extents that they keep, so
  nothing finds them short today; a strap that a later change lengthens
  would keep its stack's cuts. *Proposal:* the cuts between two straps
  drawn from the straps' final shapes, in one place, as many as fit, so
  that every strap that the rows draw holds x.18 by construction.
- **The tap distance that a lowering keeps is the rule at the rows' placed
  space** (!308). `taps.holds` reads each row's reach from the rows as
  placed, where `auto` gaps put an n-well as near n-diffusion as the rules
  allow, so LU.3 and LU.4's 15 µm holds it, though the drawn layout's gaps,
  wider, put the well 1 µm or more away, where the rules allow 20 µm: 8c's
  preamplifier, its matched rows 0.165 µm taller, couldn't keep its upper
  quad row within 15 µm of its tap, where the sign-off test of the drawn
  cell held it to 20 µm. A placement bound, the loads and the quad at least
  590 nm apart, placed the well that far, and the lowering widened the
  gap to the 1105 nm that the routing needs, as it would for any bound up
  to it. *Proposal:* the lowering re-reads the rule as it widens
  the gaps, which only grows the space and never lowers what the rules
  allow, or reports that a placement bound would raise it.
- **Two joins of a matched device's Metal1 that the lowering doesn't see**
  (!317). The lowering holds at the figure every via whose Metal1 its
  graph joins to a matched device's strap, head or terminal, as the
  matched cuts' check reads the cell's Metal1 by connectivity; two joins
  are the check's alone. A parent's Metal1 joined to a child's matched
  device: the parent's lowering knows its own rows' matched pins, not a
  child's, so a via that it stands on Metal1 joined to a child's matched
  strap keeps the layers' own pads (the DAC comparator, which places the
  StrongARM, has none short). A frame's tap rail whose matched devices
  stand in another frame: the rows draw a rail on a matched net tall
  enough for a first via's pad only where a matched group of its own frame
  is on that net (`native._rail_width`), so a rail that the routing joins
  to another frame's matched devices stays at the least (the Miller OTA,
  whose rows stand in frames, has none short). *Proposal:* a child's
  layout marks the pins of its matched devices' metal for its parent, as
  the rows mark their own (`NativeRows.matched`), and the frames read
  every frame's matched nets before they draw their rails.
- **A filled via thins its cuts by its own surroundings, so mirror images
  may keep unlike counts** (!317). `_contact_cuts` drops a matched via's
  cuts, furthest from its one cut first, until its metal keeps its space
  from what stands beside it; where two vias that the picture draws as
  mirror images have unlike neighbours, they keep unlike counts, which
  only the symmetry test would catch, through their resistances. None does
  in today's layouts. *Proposal:* thin the vias of a correspondence
  together, to the count that both keep.
- **The fill between pads side by side on one run draws metal that the
  wire already covers** (!331). The lowering's first fill between two
  via pads on one run (`$pad_join:<run>:<i>`, the loop in `_lower` before
  `_joined_gaps`) fills their gap whatever covers it, as where the run's
  wire is as tall as the pads (`segments_test`'s pads on a gf180mcuD run
  along x); every such pair shares its run's join, so `_joined_gaps`
  alone would fill each gap that is open. The loop stays so that no
  layout's golden moves for the same metal. *Proposal:* drop the loop
  when the goldens next move for another reason, and with it the shapes
  that it adds where the wire covers the gap.
- **A hazard's answer cites one source for every class's figures, which
  every block's sign-off table prints** (!335). `ResistorCurrents.source`
  is one string per PDK: with `poly_p`, gf180mcuD's reads "GF180MCU
  design manual, 10.1 (PRES.8) and 10.3 (HRES.11)", and the resistor
  current line prints it in each of the PDK's tables, those of blocks
  without resistors too, so adding the class changed the line in 26
  tables though no measurement moved, and a block of `poly_high` alone
  now cites PRES.8. The voltage answer's source is one string too.
  *Proposal:* a source per figure, which a block's line cites for the
  classes that it has, with or after step 3 of
  proposals/done/estimates.md, whose provenance says whose each figure is.

- **A figure that the pool's planning reads reaches every check of the
  pool** (!345). Each of the five checks that read the electromigration
  check's pool finds its conditions again, `conditions_of`, to bind the
  pool, so sky130A's column at 125 °C, which covers a use there, as
  the inverter's, is loaded by all five programs, and a block's decline or
  override of it reaches the planning and the five report actions alike;
  an edit of the column's figures reruns the four readers' reports, which
  write the same bytes. *Proposal:* the pool's plan records the conditions
  that it planned, which its readers bind, and whether the use's
  temperature was covered, so that the planning and the electromigration
  check alone read the limits. decisions/pdks_and_tools.md rejected
  reading coverage from the plan as it is, where a pool that plans
  nothing, as a spec that declares no DC state or activity, reads as one
  that no limits cover; a plan that says which it is, with the uncovered
  use's error, answers that.
- **A use's lifetime reruns its spec checks' planning, which doesn't read
  it** (!345). The lifetime is a field of a use's requirements, which the
  spec checks' planning and reports, and the symmetry check's, read
  whole, so moving the inverter's sky130A use to 125 °C reran its spec
  checks' planning, four actions, and their two reports, which simulated
  nothing, and its symmetry check's planning and report, which wrote the
  same bytes; moving all of sky130A's uses, as a first draft of !345 did,
  reran 424 planning actions, about 1060 s of their logged time, and 50
  report actions, about 140 s. *Proposal:* a build step extracts the
  requirements that a spec reads, without its `ledare.Lifetime`, for the
  actions that don't read it, as an estimate's part is extracted
  (decisions/pdks_and_tools.md, "A program reads the part of a PDK's file
  that it needs, ..."), so that only the pool's checks rerun.

## Footguns

- **A bench's energy takes in the trapezoidal rule's ringing at ideal
  complementary clock edges** (!390). The StrongARM's dummy switches turn
  on as its reset switches turn off, `clkb` against `clk` on both sides
  of a node, at once, with nothing before layout to damp the edges. The
  trapezoidal rule, `Tran`'s default `method`, rings there; the clock
  sources' currents ring with it, and the energy that the bench
  integrates from them takes the ringing in. Before layout the worst
  energy per decision is 0.462 pJ on sky130A, against 0.376 pJ by Gear,
  and 1.407 pJ against 1.378 pJ on gf180mcuD (its reset switches then in
  one finger). After layout the wiring's resistance damps the edges, and
  the two agree within 0.6 %. A schematic spec's energy passes or fails
  against its limit with the ringing in it, and nothing shows how much of
  it is the rule's.
  *Proposal:* a spec that integrates a source's charge recomputes its
  worst condition by Gear and reports both figures, so that a method
  that moves the figure shows where it does.
- **DMF.5's judgement is named in Ledare's Python** (the PDK-data
  cleanup's MR). The guideline gate and the sign-off table judge
  gf180mcuD's DMF.5 by its landings' provenance, Ledare's on generated
  routes, which have no end-pad technique yet, and the block's on what it
  draws, by the ID in guidelines.py's `problems` and table.py's
  `_package_guidelines`, where every other ID that Ledare's checks judge
  is the PDK's answer, `package_guidelines` in its sign-off file
  (decisions/pdks_and_tools.md, "Ledare's Python names no PDK, ...").
  The guard doesn't catch it, as it names no PDK. *Proposal:* when G13,
  which reworks DMF.5's judgement, lands, give `PackageGuidelines` the
  guidelines judged by landing provenance, and read DMF.5 from it.
- **The voltage test and its sign-off line mark the report that they
  judge, so judging it twice judges a marked report** (!380).
  `voltages_reading.as_taken` sets an overridden estimate's items' figure,
  ratio and `over`, `own_figures` clears `over` of an item within the
  block's own transient figure, and `known_problems` marks what each entry
  accepts, all on the report given. The table reads each report once, so
  its lines are right, but a second `table.voltages_line` on the same
  report, as a test of two listings wrote first, finds the items within
  the figure no longer over and refuses the figure as holding nothing; a
  test that compares two listings must build the report twice. *Proposal:*
  judge a copy, or make each pass idempotent, keeping the measured `over`
  apart from the judged one.
- **`//ic/blocks:all` holds the aggregate suites of every block's checks**
  (!380). A run of the blocks' targets by name that names
  `//ic/blocks:all`, for the root package's own tests (the voltages'
  reasons, the area table), takes `drc_tests`, `spec_tests` and the rest,
  every block's tests: beside //ic/ledare/... and
  //ic/framework_tests/..., 1515 tests with it and 834 without.
  *Proposal:* the suites in a package of their own, `//ic/blocks/suites`,
  so that the root's `:all` holds its own targets alone.
- **An overlay's column can stand on either side of the picture's below
  and draw the same** (!388). The lowering keeps no order between an
  overlay's column and a column of the picture that it is drawn over: the
  double tail's crossing turns at T and U, between its clkb risers K and
  L, but moved outside them (columns 34 and 92), T and U draw the
  identical cell on both PDKs, the high line's m4 turning on the axis
  side of K, as drawn, either way. So a picture shows an order that its
  drawing needn't keep, and a reader can't tell from it which side of a
  riser a turn stands. *Proposal:* the lowering orders an overlay's
  column against the base's columns that it stands beside, as it orders
  the base's own; or explain says where it doesn't.
- **`relabelled_fingerprints` can't tell that a test's draw left a
  statement's vias behind** (!332). A block's parameters that name the
  vias that keep one cut (`single_cuts`'s `at`) name them after the
  picture's columns and lines, which the test relabels; the test's draw
  states them, relabelled by `relabelled_statements` with the relabelling
  that `relabelled_fingerprints` gives it, but a draw that states them as
  they were draws the same layout wherever the named vias can't take a
  second cut, as on the folded cascode: the lowering tries, fails and
  keeps one. `fingerprints`, which holds the layout, fails where the
  renamed lowering finds other vias; the folded cascode's draw checks
  that the lowering found each named via itself, and another block's
  test that states `at` must do the same. *Proposal:* the test's draw
  returns its layout, from which `relabelled_fingerprints` takes the
  fingerprint and checks the vias that the lowering found.
- **A testbench may place its block's module only once** (!285). The
  electromigration and voltage checks find the block under test in an
  activity's or a DC state's testbench by its module
  (`operating_point._flat_devices`), which they refuse to find twice; and
  a module is named by a hash of its content, so a bench that drives a
  block from copies of itself, the inverter's from inverters at its own
  sizes, places the block's module once per copy, and once more, and the
  checks fail. Step 7a's chain of copies is a module of its own
  (ic/blocks/drivers.py), which the testbench places once, beside the
  block. *Proposal:* the testbench names the instance under test
  (`Activity.dut`, the benches' "DUT"), which the checks find by its name
  rather than by its module.
- **A condition made by `replace` escapes the cap on its supply** (!284).
  `Conditions.resolve` caps a stated supply at the highest that the PDK's
  voltage figures allow (decisions/specs.md, "A supply that a test states
  is capped at the highest that the PDK's voltage figures allow, ..."),
  but `Condition` is a plain dataclass, which a spec or a bench can make
  with `replace(condition, supply_scale=...)`, as the low-offset OTA's
  spec does for its nominal follower, at 1.0, and the current DAC's bench
  test at 1.1 on gf180mcuD. One above the cap would simulate there, and
  the report's cap wouldn't name it. Nothing does today. *Proposal:* a
  `Condition` that caps its own supply when made, from its PDK, so that
  no path around `resolve` reaches beyond the figures.
- **A package's `__init__.py` is in every program that imports any of its
  modules** (!282). Python runs it first, so the electromigration
  package's, which re-exported `check.measure_layout` and
  `simulation.simulated` for the sweep, brought the whole check, its
  networks and `ElectromigrationReport`, into any program that imported
  the pool's module alone; 6a removed the re-exports to give the voltage
  check's action the pool's library alone (`:simulation`). The signoff
  package's libraries go the other way: `:catalogue` and `:voltages`
  leave its `__init__.py` out, so a program that holds them alone imports
  the package as a namespace package, and one that holds `:signoff` too
  as a regular one, alike only while `__init__.py` imports nothing.
  *Proposal:* each package's `__init__.py` in a library of its own, which
  its other libraries depend on, and a lint that refuses an import in it.
- **A rail-join conflict doesn't compare the two rails' heights**
  (!262). The Miller OTA's frames aligned at their top rows' tops on
  gf180mcuD, until !268, and one `m2` run joined the core's top rail to
  the second stage's. With the core's drawn 0.9 µm tall and the second
  stage's at its least, the run's landing on the shorter couldn't be at
  its line: the conflict named only `well2.rail.left.end`'s pin window,
  0.26 µm short, not the two rails' heights or their middles, 0.26 µm
  apart.
  `rail_widths` per row and `align="top"` can make the two disagree.
  pictures.md documents rail alignment and landing constraints, but the
  conflict doesn't name both rails' heights and middles.
  *Proposal:* the conflict names the rails' heights where a run along a
  line lands on two of them, as it names a rail's height for a width, or
  `place_frames` refuses rails of different heights that the picture
  joins on one line.
- **Aligned frames stretch the shorter without a word** (!268). Aligned
  at their tops, the Miller OTA's core stood as tall as its second stage
  on gf180mcuD: the lowering widened its gap above its ground rail to
  2.5 µm, for `vss`'s step to the second stage's rail, and the one
  between its tail and its pair to 1.41 µm, for `ibias`'s run below the
  second stage's bias gates, where its own routing needs 0.18 and
  0.26 µm. The frames' description gives each gap as placed and as
  stated, not that another frame's rows set it, so !262's review saw the
  1.18 µm step and not the rest: aligned at their bottom rails, each frame
  as tall as its own routing needs, the cell is 9.2 % smaller, where the
  step alone was worth 3.5 %. The stretch also took 17 lowerings, each a
  step of it, which !262 put down to its wide wires: aligned at their
  bottom rails, at the same widths, the layout is drawn in 5, as at the
  least widths, and its layout test takes 36 s rather than 51. And !262 took it that a picture can't hold
  a second pair of rails level beside the alignment's, which a run
  between landings on both does (pictures.md, "Frames side by side",
  says so since). *Proposal:* `draw` reports each frame's height against
  the least that its own rows and routing need, and names the
  constraints across frames that widened a gap beyond it.
- **A run between two vias may be drawn at no length, a rail taken on in
  its place** (!268). The Miller OTA's first picture with its frames
  aligned at their bottom rails drew `vdd`'s step on `m3`, then an `m2`
  run on the second stage's top rail's line to a landing beyond the
  rail's bracket. The lowering stood that landing at the step, the run at
  no length, and took the rail's `m1` on beneath the run's whole 6 µm
  instead, which the picture shows as `m2`: the drawing passed every
  check, and only the electromigration report's `vdd` `m2`, 0.00 of its
  limit, showed it. The picture now draws the rail taken on to the step.
  *Proposal:* explain notes a run that the lowering draws at no length,
  or a landing beyond a bracket stands as near the rail's end as its
  orders let it.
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
  meshes each net's union itself (`mesh.meshed` in its package).
  *Proposal:* the union of a net's shapes on a layer, as rectangles on
  the shapes' own edges, in geometry.py, for a check that measures
  metal.
- **A path of one net doesn't let what it joins stand together** (!258).
  The lowering keeps two items of a net apart, a space between them on
  each layer, unless a run between them joins them on its layer; one that
  joins them through bends, or through other items, doesn't. So `m3`
  drawn up from one of a resistor head's two landings, across and down to
  the other, the divider's first way to join them on a second layer, was
  refused: the lowering asked 0.84 µm between the loop's leg and the
  other landing, which the head holds 0.55 µm apart at most; and so was an
  `m3` feed from an end head's landing down past the head, kept 0.84 µm
  below it, where the rail stands nearer. Only a run straight between
  them, which a label between them leaves to an overlay, joins them.
  pictures.md, "Wires", now describes this limitation. *Remaining
  proposal:* name the two items and the run that doesn't join them in
  the conflict.
- **An activity with too few periods passes without a word** (!254).
  The electromigration check measures the last period of an activity's
  transient, which is periodic only if the activity runs enough periods
  before it from the initial operating point, which the spec states by
  the transient's stop time. Today's run two; a scratch probe found the
  second's supply current within 0.004 % of a third's, and within 0.14 %
  for the double tail at ss and 0.9 of the supply on sky130A, but nothing
  in the check would notice an activity whose last period isn't
  periodic, as one that starts far from its periodic state could be.
  *Proposal:* the check compares each terminal's average over the last
  two periods and fails beyond a tolerance, as `KCL_TOLERANCE` holds the
  balance, at one more period a transient.
- **A current below the 1 pA floor can still move a figure past
  `_ROUNDING`** (!256). `FLOOR`, 1 pA, says when a device draws
  current, and `_ROUNDING`, 1e-9 of a figure, when one condition puts
  more through a wire than another; nothing ties them. Rebased onto step
  8's passive corners, the Miller OTA's compensation capacitor's DC
  rounding, about 0.1 pA on sky130A and different at each capacitor
  corner, moved `out`'s `m3` by 2.7e-9 of itself, so that its report
  named `passives lh` where the typical corner had carried as much: the
  floor now holds for passives' currents too, but a MOSFET's leakage
  under it is still placed. *Proposal:* every device's current under
  `FLOOR` let in as none, once the blocks' figures can move by it, or a
  rounding scaled to the net's current rather than to each figure.
- **A steered state built as a testbench of its own pays sessions of its
  own** (!271). Since !267 a pool combines the requests whose testbenches
  differ only in their sources' DC values, so a DC state that holds the
  inputs apart on the typical state's own testbench, as
  `PreampBench.testbench(held=...)` does, costs no session; the
  resistor-load preamplifier's `held_apart`, the same circuit without the
  typical testbench's AC values, took 25 sessions of its own in its pool's
  first stage, and nothing said so: the figures are the same either way.
  *Proposal:* the pool's plan says, for each DC state, how many sessions
  it shares with the typical one, which a spec's author reads in its log.

- **A feed from a collector's end contact on another layer fails in the
  lowering, in the routing IR's words** (!272). Drawing the Miller OTA's
  lane to CC on `m4` straight from M6's drains' track's end contact
  (`out.sd↑ •┅┅┅`) expands, and the lowering refuses it:
  "wire.well.Q+11-K: driver_0.out.sd.collect.via5 is not an endpoint on
  m4; declare a Via for a layer change". A contact's via reaches its
  track's layer alone; the picture's fix is a one-cell run on the track's
  layer to a via of its own (`•━•┅┅┅`), which the message doesn't say.
  *Proposal:* `expand` refuses a run of another layer than the track's at
  a collector's contact via, naming its cell and saying to draw a via a
  cell along.

- **A completion spaces a column from the via at the end of its own
  hop** (!272). With the Miller OTA's lane to CC on `m4`, `draw` completes
  `via.Q+13.well left of wire.K.tail-well (on m4)`, the via up from M6's
  drains' track and K's column, which the lane's `m4` feed and its bend at
  K join, so the two are one conductor; with a hop from K to a via of its
  own, as the lane was first drawn, it completed `wire.K.tail-well left of
  via.K+7.tail (on m4)` too, which kept that via's pad an `m4` spacing
  from K and took two more lowerings. The completion skips the layer of a
  run that joins two objects, but not of runs joined through a bend. The
  first costs nothing, as the via stands 4.15 µm left of K; the second,
  with its hop, cost 0.515 µm of the gap to the compensation, 15.9 µm²,
  until the via stood on K. *Proposal:* the proof needs no separation
  between shapes of one net that its runs join on the layer, through
  bends too, so that `draw` completes no order between them.

- **Magic's extraction warnings reach no check** (!273, !279). SKY130's
  antenna probe found Magic's `extract all` leaving feedback entries
  that no test prints, as LVS passes:
  - "device missing 1 terminal; connecting remainder to node vss" at
    each of the rows' 12 end dummies in the current DAC, the mirror bank
    and the resistor-load preamplifier, which no other block's warns of;
  - "Label "vss" attached to more than one unconnected node", and
    `vdd`'s, in the DAC comparator, which `finish` finds connected.

  A warning that marks a real open or a device extracted otherwise than
  drawn would pass the same way. Magic prints none of them: the antenna
  check, which extracts every sky130A layout in DRC's action since !279,
  sees them only in `feedback count`, the same 12 and 4 before its own
  check, and keeps them out of DRC's report, as they are about the
  netlist that LVS compares. *Proposal:* the extraction reports its
  feedback entries with their text (`feedback find` gives each), and a
  test fails on any that it doesn't expect, the end dummies' named once
  by the rows.
- **Ledare's fixtures built circuits that no block could** (!274).
  Floating gates failed twelve of Ledare's test targets, each on a
  fixture, and no block:
  - the rows', fingers' and matching tests' fixtures built manufacturable
    modules without ports (`netlist.build("rows", [])`), fragments that
    the tests read for their MOSFETs or placed by hand;
  - two put a gate on a net that nothing else is on and no port is:
    statements_test's M2, whose gate no picture routes, and
    rows_check_test's MA.

  Each now gives its module its nets as ports (`Netlist.nets`, added for
  them), or the gate's net a port, pinned on the gates' strap; the block
  that places matching_test's routed pair exports the pair's pins as its
  own. Every net a port switches the gate check off for the module,
  which a fragment wants; but eleven places in three files write it
  inline, where a reader can't tell a fragment from a fixture that is
  meant to meet the rule, and the next test may copy it to pass the
  check. *Proposal:* a named helper for the tests' fragments, in a
  testing module of ic/ledare/schematic, that builds a module whose nets
  are all its ports and says why, so that the idiom is written once and
  reads as a fragment's.
- **`finish` passes a terminal that DRC fails for its area** (!279).
  The rows draw each source and drain a pad of `m1` that routing extends,
  and the lowering holds what it routes to each layer's least area
  (`Tech.area`), but `finish` checks no area. The antenna fixture's lone
  NMOS, its pads unrouted, finished, and then failed met1.6 and m1.6 in
  sky130A's decks (0.075 µm² against 0.083) and M1.3 on gf180mcuD. No
  block meets it, as every block routes its terminals; a fixture, or a
  net that a picture leaves at a terminal, meets it at DRC, after the
  layout's action. The fixture ties its source and drain to the tap's
  rail instead. *Proposal:* `finish` names each piece of a net that is
  under its layer's least area, as it names an open.
- **Nothing checks that an action's program holds no judging code**
  (!283). verification.md's "No action's program contains a test's
  judging code" is held by a cquery that a merge request's author runs by
  hand. !281 split the catalogue into a library of its own, for the DRC
  test's `claims`, and left the sign-off package's report.py, which every
  check of a hazard writes its report with, depending on it, so that 5a's
  action, the first to write a SignoffReport, would have carried the
  DRC test's judge; only reading the BUILD file found it. *Proposal:* an
  analysis test over the actions' programs (`:drc`, `:lvs`, `:extract`,
  signoff's `:report`, a block's planners and tools, a layout generator)
  with an aspect that collects their dependencies and fails on any
  library tagged `judges` (`:reading`, `:matching_reading`,
  `:catalogue`, the electromigration package's `:report`, `:listing`).
- **Which gate Magic's antenna check starts a node from is its hash
  table's** (!289). Magic visits a cell's devices in the order of a table
  keyed by their coordinates, its subcells' first, and the check started
  each node from the first gate that it visited, so whether a flat
  fixture of a node split at `m1` found the gap hung on where its two
  gates stood: the review's probe placed the second on either side, and
  Magic happened to start from it both times. The antenna fixture puts
  that gate in a subcell, whose devices come first whatever their
  coordinates. A module built with `Netlist.build` is placed only with
  `layout.cell.place`, as `Layout.instance` wants a schematic generator,
  and the subcell needs its body as a port joined on `m1` to its
  parent's, as `finish` reads two nets' taps on the substrate as a short.
  *Proposal:* `Layout.instance` takes a module without a generator with
  its finished cell, so that a fixture of hierarchy needn't reach into
  `layout.cell`.
- **A fixture pins only the joins that it draws** (!289). 4b's first
  antenna fixture joined its two gates through a lone `via1` and `m2`,
  the one join that Magic's check already held to the plane checked,
  while `Layout.via` stacks its cuts at one point and the rows' gate
  straps stack `licon` on `mcon`, which the check let through to the
  planes above; its review found it with a probe of stacks, and the
  fixture now joins them as `Layout.via` does. *Proposal:* a fixture of a
  check that reads connectivity draws its joins with Ledare's own
  primitives, as a block would, a stack of vias up two layers at least.
- **A slack taken whole from a measure that errs high fails that measure
  again** (!291). The tap distance's branch and bound gives a ceiling that
  may be up to `TOLERANCE_NM` above a row's furthest point. 5a's reach let
  the lowering move rows apart by L − F of that ceiling, and 5a-2's first
  draft by 2L − S of it. A row 8 µm tall, placed again at that spread,
  measured 1 to 3 nm beyond sky130A's 15 µm, so its own rows refused it,
  though its furthest point was within the limit. 5a-2 now leaves the
  tolerance in each reach (decisions/rows.md). Any later constraint that
  the lowering takes from a check's measure has the same edge, wherever
  the rows placed again, or the finished cell, are measured against it.
  *Proposal:* the module refines its search below its tolerance where a
  measure lands within that tolerance of the limit, so that a reach
  needn't leave it; or `Furthest` states its tolerance beside its value,
  so that whoever derives a slack from it sees the tolerance.
- **A band's comment hides a column drawn past its start** (!294). The
  parser reads everything after `#` as a comment, so the StrongARM's
  columns of `vss`, drawn at the cell's right side past the pair's and
  the tail's comments (`]  # M1 | M2`, `# M0 | M0`), vanished on those
  lines, and `check` said only that a run ends at nothing, on the line
  above, without naming the comment that cut it. Each comment had to be
  moved past the column by hand. *Proposal:* the parser names a comment
  that starts left of a column whose run goes on above and below it ("the
  comment at line 28, column 100, covers column 138's run"); or the
  formatter keeps the bands' comments right of the picture's rightmost
  column.
- **A parameter that changes only the layout makes two cells of one
  name** (!297). Cells are named after their circuit's hash
  (layout_library.md, "A layout is a cell per module, ..."), and the
  inverter's `well_tap_between_rows` changes its layout but not its
  circuit, as the StrongARM's stated `pins` do theirs. So a buffer whose
  second stage has the first's widths and the well tap fails to finish:
  "two different cells are named inverter_a18e6074aa0c", which names
  neither the instances nor the parameter that differs. No declared
  target meets it, but sweeps.md's example of the buffer's sweep did,
  whose first stage at inverter_x3's widths lacked the tap that
  inverter_x3 sets, and the review found it only by running the example.
  *Proposal:* a cell's name includes the layout's parameters that the
  circuit doesn't, and LVS pairs it with the circuit's subcircuit by its
  module; or, until then, the error names both instances and the fields
  in which their parameters differ.
- **A figure in a descriptor is every fixture's figure** (!300). Ledare's
  tests draw their fixtures with the PDKs' descriptors, so setting
  sky130A's tap distance to the 6 µm that the user decided broke the tests
  of eight of Ledare's fixtures whose subject isn't latch-up, 6.3 to
  9.4 µm from their taps, though no block's layout moved: 97 of
  fingers_test's 300 random pictures, the crossing, width and statement
  cases, rows_check_test's StrongARM and cascode, hierarchy_test's
  inverter and matching_test's pair. The proposal's step 5c named the
  descriptor, the sign-off tables and the blocks' tests; only a run of
  `//ic/ledare/...` found the rest, after every golden and sign-off test
  of the blocks had passed. 5c draws them at Magic's 15 µm through
  `fixture_pdk` (decisions/rows.md, "A fixture of Ledare's whose subject
  isn't the tap distance draws sky130A at Magic's 15 um, ...").
  *Proposal:* a step that moves a figure that the rows or the lowering
  read probes `//ic/ledare/...` with it before it is planned; or each of
  the descriptor's figures that a fixture may break has a comment naming
  the fixtures that sit near it.
- **A report's `unchecked` doesn't say whose reason it is** (!305, !309).
  The pool checks' reports put a block without a spec, a spec that
  declares no DC state and no activity, and a PDK that answers the hazard
  unchecked in
  one string (`pool_measuring.unchecked`), and the electromigration report
  the block's opt-out with the first two. Rating a line Unchecked where
  the block could change it and Unsupported where nothing could meant
  tracing each path: `lines` gives a hazard that the PDK answers unchecked
  `_unanswered_line`'s line, and each test fails a block with nothing to
  read that its BUILD.bazel doesn't list, so `_opted_out`'s second branch,
  the report's own reason, which its docstring said was the PDK's or a
  block's without a spec, reaches a table's line in no case, and takes
  only the PDK's reason, from a line function called by itself. The table
  rates it Unlisted, as its reason is the PDK's today. Since !309 the
  table doesn't list what it rates the PDK's, so a block's reason that
  took that path would hide the block's line, where it had shown it under
  the wrong rating. A PDK's sign-off file has the same gap: a hazard
  answered unchecked until the step of signoff.md that builds its check
  is Ledare's gap, but its answer reads as the PDK's, so the table would
  hide it; none is so answered today.
  *Proposal:* the reports say whose reason it is, the block's or the
  PDK's, in a field of its own, so that the table rates by it rather than
  by the path that brought it.
- **Explain doesn't identify free columns over a matched row's gates**
  (!317). The StrongARM's clock columns, which
  nothing but the orders places, stood 1.12 µm from the axis between the
  input pair's gates under step 8c's rows, held there by an order that
  `draw` added against the input's column; once the outputs' first via1s
  had 0.5 µm pads, `draw` added others instead, and the columns stood
  0.56 µm from it, over the gates, 9.33 % of each member's gate area under
  the clock's m3. Only the matching test said so, after layout; a spacing
  from the tail's metal that happens to land the columns over the drains
  put them back (`_CLOCK_COLUMNS`). `same_metal(*members,
  coverage="none")` now keeps metal off a matched group's gates.
  *Remaining proposal:* explain lists the free columns that actually
  stand over a matched row's gates, beside their bounds.
- **A README's table of a check's figures goes stale without a word**
  (!345). The buffer's, the double tail's and the resistor-load
  preamplifier's tables of their electromigration figures on sky130A at
  90 °C didn't match their reports at main: the buffer's `via3` read 0.23
  of its limit where the report gave 0.12, the preamplifier's `vdd`
  `via2` 0.88 where it gave 0.45, and the double tail's worst was `vdd`'s
  `via1` at 0.60 where the report's is its `m2` at 0.57. Nothing holds a
  README's figures to the reports that they quote, so a change that moves
  them leaves them as they were: the buffer's worst `via3` carries
  0.058 mA, about half of the 0.111 mA that its README gave its one cut.
  *Proposal:* a test holds each quoted ratio to its report within its
  rounding. (A README's figures from a generated table in the source
  tree, as the sign-off table was, would conflict between merge requests
  as the tables did: decisions/verification.md, "Ledare renders every
  block's and variant's sign-off table, ...".)
- **The resistor preamplifier on sky130A draws other cells at its derived
  gaps stated** (!405). Its layout's rows are all `auto`, and drawn again
  with the gaps that they derived pinned, two of tail1's collector's vias
  stand along the other axis, which `derived_gaps_test` in
  ic/framework_tests holds to differing (`UNLIKE`, which pins the
  difference): on the derived gaps, the second cuts' recovery forces the
  turns of the groups that conflicts found with the free gaps freed can
  shrink along alone (`_forced_turn`: the landings at A's bias and mid
  lines, then E's, F's, G's and H's vias), and stated, no gap is free, so
  `_second_cut_room` gives no conflict and every group that the placed
  conflicts name turns, tail1's collector's vias with the landings. Every
  other block's layout whose rows' gaps derive, the folded cascode's among
  them (drawn so once, at 1f3f4d28, which the test leaves out for its
  time), and every picture fixture with such gaps, draws the same cells
  stated. *Proposal:* where no gap is free, the recovery forces the sole
  group that can shrink along a placed conflict's one axis, as it does
  along a freed one, so that stated gaps turn the vias that derived ones
  do; which layouts it changes, a draw of every block shows.

## Usability and ergonomics

- **A layout's decision memory that its schematic doesn't show stopped
  its spec's planning, at a condition that the error didn't name** (!390).
  With M7 and M8, the StrongARM's output reset switches, in two fingers
  of 0.5 µm on sky130A, the bench's threshold scan raised "threshold scan
  has no resolved negative-to-positive transition" while the spec after
  layout planned, and the plan action's traceback named no condition,
  test or stage; a probe that ran the scan at each of the 20 conditions
  found the one, fs, 125 °C and a common mode of 0.8 of the supply. There
  a decision followed the one before: after a positive one every input
  from -1.0 to +0.5 mV decided positive, and after a negative one every
  input from -2.25 to -0.75 mV negative, though both outputs reset to
  1.799 of 1.800 V. The schematic, in one finger or two, and the
  one-finger layout, under the old picture or the new, decided cleanly
  there; three arrangements of the two-finger row had the memory, and so
  did the layout with the clock's spacing from the outputs put back, and
  their extracted PMOS junctions are mirror images. Why is unknown, so
  sky130A keeps one finger. *Proposal:* the planner names the condition,
  the test and the stage of a measurement that raises; and a bench check,
  a threshold scanned up and then down at each condition, that tells a
  memory from an offset before layout and after.
- **What the room for second cuts costs is nowhere reported** (!388). The
  lowering widens the rows for the second cuts that it tries, and nothing
  says by how much: the double tail's second cuts on `fn` and `fp` took
  32 of gf180mcuD's 249 µm² and 13 of sky130A's 168 µm² before its dummy
  switches, and 41 of 272 µm² and 7.5 of 179 µm² with them; its tries at
  `clkb`'s gate accesses on sky130A, which kept one cut anyway, 19 µm²
  (198.5 against 179.2 µm²). Each was found by drawing the block with the
  nets stated. *Proposal:* the lowering's report of the vias that it kept
  (`Layout._cuts_kept`) also says what the cuts that it doubled took, the
  cell drawn with and without them, which a probe or the sign-off table
  can show, so that a block's author sees where the strict default costs
  area.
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
- **Passive rows still need kind-specific branches after placement**
  (!216). `PassiveRow` and `_passive_row` now share their terminals,
  optional rail and bounds, but `native.py`, `layout.py` and the picture
  expansion still branch on their kind. *Remaining proposal:* native
  placement gives each passive row its data once, including the lines
  its labels stand on, which the layout and expansion read rather than
  its kind.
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
- **A finger doesn't say which diffusion its source and drain are**
  (!238). `fingers.Finger` gives the side of its channel that its source
  is on, and `fingers._beside` finds the diffusion on a side but returns
  its nets, so the electromigration check, which puts each finger's
  current into its source's and drain's diffusion, finds the shapes again
  with a copy of `_beside` (`entering._beside`), which must
  recognise them as fingers.py does. *Proposal:* a finger carries its
  source's and drain's diffusion shapes, as it carries its channel and
  its run.
- **A spatial index and disjoint sets are written twice** (!261).
  connectivity.py's `_Index` and `_Sets`, with which `Layout.finish`
  finds shorts and opens, and the electromigration check's `Index` and
  `Sets` (electromigration/shapes.py) are the same structures,
  rectangles by the squares of a 2 µm grid and union-find over indices,
  apart in small ways: `near` gives a set in one and a sorted list in the
  other, and the sets have a size in one and grow in the other. Splitting
  the check into modules made its copies public to its own modules,
  beside the private ones. *Proposal:* one module of them in
  ic/ledare/layout, which both import.
- **Each check builds a block's spec from its files its own way**
  (!238). The symmetry test (`check._spec`), the electromigration test
  (`electromigration.main._spec`, a copy of it), the spec runner
  (`runner.run_spec`), the sweep and the children test each import the
  generator and the spec class by `module:name` with an `_import` of
  their own, parse the parameters, build the schematic and read the
  requirements (`requirements.read`). *Proposal:* one function that
  builds a block's spec from its references and files, which each calls.
- **The Miller OTA's passive-corner checks are a tool that patches the
  descriptor** (!255). `sky130_passive_sweep` runs the block's sweep
  with one of the descriptor's passive corners in place of the typical
  one, as its spec's tests name none; since step 8 a test can name them
  (decisions/specs.md, "A test names the passive corners at which it
  measures, ..."). *Proposal:* the Miller OTA's phase-margin tests name
  the passive corners, in an MR of the block's own that measures what
  its results and its simulations become, and the tool goes.
- **A hook declares one case a method** (!254). The comparators declare
  four activities each, the smallest input of either sign at either end
  of their input range, as four one-line methods calling one helper, and
  the current DAC three DC states alike (!233): a hook takes no
  arguments, where a `@spec` test is run at each of its conditions,
  `sweep("common_mode", 0.5, 0.8)` among them. *Proposal:* a hook
  declared over values, as a test is over its conditions, each case
  named by its method and its values.
- **Each check that reads a block's children widens its struct** (!256).
  `_children_of` copies what each reader needs of a child's
  LedareBlockInfo into a struct: its label, generator and files for the
  parameters merger and the children test; step 6 added its spec,
  requirements, layout and opt-out for the children test's `cooler`, and
  its `known_overcurrents` for the parent's electromigration test, and
  `_child_arguments` a `uses` flag, so that only the children test gets
  a child's requirements. Since !278 the struct carries the child's
  `known_violations` and `unchecked` whole, which hold every check's
  listing, so a check that reads its children's listings no longer
  widens it; its use and its files still do. *Proposal:* the struct
  keeps the child's LedareBlockInfo whole, and each rule reads what it
  needs of it.
- **A placed block's nets and devices have two names** (!256). The
  matching test and the electromigration report name a net inside a
  child by its instances' path, `X1/mid` (`cell.Nets`, the cells'
  paths); ngspice, its probes and the devices' currents by the flat
  netlist's, `XX1.mid` and `XX1.M1` (`names.inside`). The check maps a
  finger's path to its device's flat name (`entering._flat_name`),
  and a report's net to a probe takes the other. *Proposal:* the flat
  netlist's names in the reports too.

- **The edit tool can't redraw a run on another layer** (!272). Moving
  the Miller OTA's lane to CC onto `m4` changed nine lines' glyphs in
  their cells by hand: the tool's edits refuse any change to what the
  picture says, and `check` only says that the picture reads and is in
  its kept form, not that nothing but the runs' layers changed, which a
  diff of explain's output showed. *Proposal:* an edit that redraws a
  run, or a column's runs between two lines, in another layer's style,
  refusing anything else that would change, and reporting what a
  `layers=` statement sized there that it no longer sizes, or the
  reverse, as no other edit changes what a width sizes (pictures.md,
  "Techniques").
- **Three things are named `unchecked`** (!278). A block's `unchecked`
  says that one of its checks has nothing to read in it (the
  electromigration test where its spec declares no DC state and no
  activity); a PDK's `Unchecked` answer to a hazard of `Pdk.signoff`
  says that the PDK publishes nothing to check it by; and
  `ElectromigrationReport.unchecked` says why the check measured
  nothing, which the test fills in from the block's. A reader of
  "unchecked: <why>" can't tell from the words whose decision it was,
  the block's or the PDK's, though the remedy differs: a spec's hook, or
  a figure from the foundry. The sign-off table now attributes block
  opt-outs as "Unchecked, as its BUILD.bazel lists". *Remaining proposal:*
  the tests name whose it is too, "unchecked by the block" or
  "unchecked: the PDK publishes ..."; structured report ownership is
  covered by "A report's `unchecked` doesn't say whose reason it is".
- **One `deck` flag per check can't say that PDKs answer a hazard
  differently** (!281). Which hazards a deck answers is each descriptor's
  (`Pdk.signoff`), but a check's key in `CHECKS` is one for every PDK,
  marked `deck` or not, and `unfinished` or not, where a BUILD file loads
  and Starlark can't read a descriptor. So a hazard that one PDK answers by
  a deck and another by Ledare's own check, as the tap distance could be
  (Magic's LU rules on sky130A, the rows' figures on gf180mcuD), has no
  form: its listing would be a deck's rule on one PDK and a figure's
  `at_most` on the other, under one key that a BUILD file reads alike.
  ic/ledare/layout/signoff's `deck_checks_test` holds every `deck` key to
  be answered by a deck on every PDK, and every hazard that a deck answers
  to have one, so such a descriptor fails it rather than the DRC test.
  *Proposal:* a check's flags by PDK, written from the descriptors into a
  generated .bzl that listing.bzl loads, or a key per answer (`antenna`
  for a deck's rules, another for a figure's).
- **A misspelt Magic rule reads as one that no longer fails** (!281).
  KLayout's report lists every rule that its deck checked, so the DRC test
  tells a listed rule that no longer fails from one that names none;
  Magic's DRC and antenna check report only the rules that fail, by
  description, so on sky130A the test can only say that no deck reports
  the entry: "it no longer fails, or names no rule". *Proposal:* DRC's
  action records the rules that Magic's deck checks, its tech file's
  descriptions, as `DrcDeck` records its options, which 2e's table could
  say too.
- **A conformance fixture can't break the tap distance with the rows
  alone** (!283). The rows hold a row to its taps by the module that the
  sign-off check holds the cell to, so they refuse to draw an NMOS beyond
  its tap: the fixture draws one within reach and then adds an n-well
  between them with `Layout.add`, which the rows never saw. A hazard that
  the rows guard needs such a later shape; one that they hold exactly the
  same (a flat figure on sky130A, with no well) has no fixture at all.
  *Proposal:* none needed yet; a step whose hazard the rows hold to the
  check's own figure says how its fixture gets past them.
- **A check of the circuit alone has its conformance fixture drawn**
  (!286). The sign-off checks' action, and so the conformance suite
  (`main.measure`), takes the cells and the circuit together, so the well
  bias's fixture, whose check reads the circuit alone, is a layout: two
  rows and two tap rows, each source and drain strapped to its tap's rail,
  and a pin on each of four ports, so that `finish` takes it, for a cell
  that nothing reads. Step 9's `schematic_only` sweep needs the well bias
  without a cell too (decision 8), and copies `measure`'s few lines of it
  (`sweep.circuit_signoff`, !307), as splitting `measure` would have rerun
  every block's sign-off action. *Proposal:* the action's checks split
  by what they read, `measure` of the cell's and of the circuit's, the
  sweep and a circuit's fixture calling the second alone, as the voltage
  check's fixture is a block of its own (`voltage_fixture`), with the next
  change that reruns those actions anyway.
- **A second tap row of a net needs its picture to join it** (!291).
  5a-2's room fixture put a tap row of vss above TRACK's rows, as 5b's
  blocks will do to meet the tap distance. `finish` then refused vss in two
  pieces, though both rails carried `@vss`. It passed only once the
  picture took both rails beyond their brackets to columns that join them
  outside the rows (`V` and `W`). Each of 5b's blocks that gains a tap row
  pays for those columns. A picture whose tap row a later change adds or
  moves pays for them again. *Proposal:* `place_rows` joins the tap rows
  of one net with a strap from rail to rail, beyond the rows on a side
  that it states; or the rail's line takes a glyph that joins it to the
  other tap rows of its net.
- **The conformance test composes the voltage check's parts itself**
  (!292). Its voltage case calls `supply_findings`, `terminal_findings` and
  `transient_findings` on the fixture's devices, as `measure_target` calls
  them on a block's, so 7c's change of what they take (each device with
  its terminals' nets, the supply at each condition) edited the test too;
  and the fixture's states and periods are at conditions named by the PDK,
  which give no supply, so the test gives each the fixture's own.
  *Proposal:* a function of voltages.py that measures a block's devices
  from readings at given conditions, which `measure_target` calls after it
  reads the pool and the conformance test with the fixture's readings and
  conditions.

- **Every check that reads the pool adds its key to every opt-out**
  (!290, !306). A check's opt-out is a key of `unchecked` (decision 1),
  and the checks that read the electromigration check's pool have nothing
  to read where the voltage check hasn't, so 6c's two checks, the
  resistor currents and the high-voltage wells, added their keys beside
  `voltages` to the three blocks that name it and to Ledare's fixtures in
  thirteen places, with the same reason twice more, and 8b-3's guideline
  of a resistor's current added a fourth in sixteen more, the same reason
  again, and a key in a fixture test's list of the table's arguments.
  *Proposal:* `CHECKS` says which check's opt-out another follows
  (`opt_out = "voltages"`), so that a target names the pool's checks
  once, which changes decision 1 and so is the user's.
- **A block's picture tests pin positions by column number** (!294).
  Three columns inserted at each side of the StrongARM's pictures, for its
  tap row's columns of `vss` beyond the rows' brackets, moved every
  position that `strongarm_picture_test` pins: the edits' summaries
  (`EDITS`, `FOUR_TRACKS_EDITS`, about 60 numbers), the comments that
  explain them (about 25), explain's notes' keys and the cells they cite,
  and the cells in two errors. The summaries were pinned again by copying
  the failure's text, the comments by hand, each number checked against
  the tool. Element names count from the nearest header column to their
  left (`end.T+3.low`, `wire.latch+1.A-I+16`), so those stayed; but a
  column with no header letter left of it is named by its number, so the
  `vdd` columns' names moved from C10 to C13 (`wire.C13.L3-low+2`, which
  `FOUR_TRACKS_EDITS` pins). *Proposal:*
  the summaries and notes name a position by the nearest header column
  and an offset, as element names do, and a line by the nearest named
  line, so that an edit outside them leaves the pins as they were.
- **A picture that a variant in another package chooses has no explain**
  (!297). `picture_explain` takes its layout as a module of the package of
  the parameters that it explains, so the inverter's binary explains
  `ROUTING` at the inverter's parameters, and no binary or test explains
  `WELL_TAP`, which only inverter_x3, in the buffer's package, sets:
  neither package can name the other's layout and parameters together, and
  `--layout` changes the layout alone. *Proposal:* `picture_explain` takes
  a layout's label and module, as `ledare_block` names its generator, or a
  binary takes `--parameters=<target>`.

- **A notch that asks to move an access's landing names nothing that
  moves it** (!308). The StrongARM's latch head, 0.46 µm wide since 8c,
  faced its PMOS row's `outp` gate access's pad across 15 nm under m1's
  spacing, and the lowering refused it, "move the access's landing". The
  landing's x is its contact's, the picture-edit tool's edits keep what the
  picture says, and an empty line inserted below the access moved nothing
  (tried); what cleared it was the rows' gap, at least 1100 nm, found by
  drawing at 1000 and 1100. *Proposal:* the message names the gap between
  the two rows that would clear it, or the lowering widens an `auto` gap to
  clear a notch of one net as it widens one for spacing.
## Tooling and iteration time

- **The Miller OTA's draw lowers its graph 17 times since two cuts by
  default, against 10** (!325, !334, !344). The pictures' layout tests
  took two to three times as long after !325: the low-offset OTA's layout
  test 16 to 37 s against 7.3 s, the double tail's authored construction's
  15 to 30 s against 9.0 s, the current DAC's test 86 to 142 s against
  52 s and the Miller OTA's layout test 130 to 194 s against 57 s, at a
  low load, and !334 moved 27 tests a size up
  (decisions/netlists_and_simulation.md, "A test's size is the least whose
  timeout ..."). Profiled on gf180mcuD (!344): at !325's parent the Miller
  OTA's draw lowered its graph 7 times with every via one cut and 3 times
  for the room between its rows, and placed the rows again 3 times; since,
  9 times with one cut, 4 with second cuts and 4 for the room, and 4 times
  again, as the second cuts' first tries contradict the rows' gaps, which
  widen once more. On each placement but the first, draw lowers again from
  scratch and first finds again the order that it added on the nearer
  rows, 4 of the 17: kept, the draw would lower 14 times and take 25 %
  less, but the layout would then depend on the gaps tried (!405;
  decisions/authored_routing.md, "A gap between native rows is pinned,
  ..."). A lowering costs about what it did, so the draw takes
  5.8 to 6.2 s against 3.5 to 3.9 s (where scipy's HiGHS 1.8.0 took more
  than one thread, 5.0 s of CPU). HiGHS's own time is 21 % of it, the rest
  Python: the separation proof 18 %, and the frames' placement 13 %, of
  which `spacing.clearance`, which compares every pair of two frames'
  shapes, 8 %. *Proposal:* the proof's pairs with each footprint drawn and
  each path of differences found once, which !344 tried, 5 % off the
  Miller OTA's draw, and the frames' clearance by an index of their
  shapes, together: each is below the 10 % that !344 kept a speed-up for.
- **Second cuts at a net's vias cost the folded cascode's draw 1.64 times
  the solves** (!332, !344). The folded cascode states the vias that keep
  one cut by name (`single_cuts`'s `at`), where it stated `f1`, `f2`,
  `p1`, `p2`, `pb` and `tail` whole, and the lowering makes room for a
  second cut at every other via of those nets: 221 solves against 135, the
  rows placed again 9 times against 6, 256 to 279 s in one process over
  three draws against 158 to 173 s, as draws spread about 5 % run to run.
  With `f1` and `f2` alone stated by their vias, 261 solves; with
  `p1`/`p2` on top, 295, and with `tail`, 311: a via that ends at one cut
  costs the lowering a try, a turn and a failed solve before it keeps one,
  and which vias fail depends on what else takes two, so naming them all
  took the fewest. Over a third of that time was the cycle check's, which
  ran all its passes where their period was 5 or more; since !344 stops
  them there, the draw takes 182 to 198 s against 266 to 295 s, its solves
  as many. Of that, HiGHS's own time is 30 %, the cycle check's 4.5 %, the
  separation proof 17 %, the statements of the same metal 10 %, half of it
  the fingers of their gates, which each of the 221 solves recognises
  again, and the room between the rows that each failure with second cuts
  finds before it turns a via, 4 %. !344 tried the proof's pairs with each
  footprint drawn and each path found once (1 to 8 % off, in pairs of
  draws under load), an index of each channel's neighbours for its finger
  (5 %), the room found only where no via turns (2.5 %) and a cycle kept
  for the checks that ask again (about 1 %): each below the 10 % that it
  kept a speed-up for. In the last placement every one of the 233 vias
  that the first solve finds making a connection by one cut takes two; of
  its 13 tries with second cuts, 5 turn vias for contradictions and 7 are
  a chain of two collect tracks' vias that the proof lacks apart, `pcas`'s
  `x` and `p1`, each turn bringing the next pair. Built and dropped (!405;
  decisions/authored_routing.md, "The lowering makes room for a second cut
  ..."): a way that the first solve's relations leave no place clear of
  the native metal of the via's row, never tried, changed none of the
  folded cascode's 221 solves, as the 13 vias that its nearer rows keep
  "between native pins that the rows fix" (in a traced draw at 1f3f4d28,
  on its fifth to seventh placements of nine) stand in chains of 10 to 24
  relations from one pin's window to another's, through wires, vias and
  orders, which no test against native metal alone sees; it drew five
  other blocks' cells smaller, but kept a via1 and a via2 of the
  StrongARM's `tail` at one cut on a size variant that draws two, and
  tried after the other way rather than never, it drew every layout as
  before. *Proposal:* a via's two cuts tried against the first solve's
  differences with the rows' offsets freed, each of its pads' edges grown
  by the second cut, for a cycle that the growth closes, which would see
  those chains and no failure that rows placed wider mend, before the
  solve with second cuts.
- **A cut's edges multiply the electromigration mesh's cells, by up to
  13.6 times** (!330). A cut's edges are grid lines across its whole
  piece, and `MESH_ASPECT` splits the slivers between them and the metal's
  edges, a via's enclosure, along their length: the networks of every
  block's 57 layouts have 3,444,598 nodes against 714,862 on main,
  current_mirror_ratio1's on gf180mcuD the most, 3,781 against 277, the
  folded cascode's 483,640 against 57,754; the check's actions take 797 s
  over the 57 targets, and up to 553 MB (!333). Without the split by
  aspect the folded cascode's nets would have 115,927 nodes and the
  current DAC's on sky130A 109,102 against 188,216, with the same
  cross-sections (the folded cascode's 23,748), which lie on grid lines
  alone. *Proposal:* no split by aspect, as `_lines` keeps every block
  within the size bound both ways, so that splitting a block no finer than
  that bound never splits it: it reverses the rule that the user decided
  on !238 (proposals/done/electromigration.md, decision 12), and needs its
  accuracy measured, also on the slivers of offset shapes that the split
  served on main (30 % of the folded cascode's nodes there).
- **An edit of one check's judging code reruns every layout check's
  tests** (!391). Eight checks' tests share one program,
  ic/ledare/layout/reading.py, which imports each of their readers: the
  voltages', the electromigration's, LVS's, the matching's, the
  symmetry's, the high-voltage wells', and the resistor current check's
  and its guideline's. So an edit of voltages_reading.py alone reran all
  eight tests of every block on both PDKs (456), the blocks' sign-off
  table checks (30), 131 of Ledare's tests and framework_tests' two sweep
  tests, about 17 minutes of test time at a load near 10, though no action
  reran. decisions/verification.md, "No action's program contains a test's
  judging code", says that such an edit "reruns its tests alone".
  *Proposal:* reading.py's one source built as a binary per check, each
  importing its check's reader alone, so that an edit of a judge reruns
  its check's tests and the tables. That entry rejects "a test program per
  check (five programs for one way of reading a report)": here the way of
  reading stays one program's text, and only what each binary carries
  differs.
- **A voltage figure's edit still reruns every program** (!282, !290).
  6c moved the sign-off answers that only checks and tests read into each
  PDK's sign-off file, which only they load, but the voltage figures stay
  in the descriptor: since 6b-1, `Conditions.resolve` caps every supply
  that a test states by them (`supply_cap`) in every program that
  resolves a condition, the spec checks', the symmetry and
  electromigration checks' planners and the children's tests, so the file
  would be in all of their runfiles, and an edit of any of its answers,
  8a's or 8b's, would rerun every planning action, the larger part of
  6a's 9,400 CPU-s. So an edit of a voltage figure reruns every layout and
  check on both PDKs, as 6a's did, though the cap reads one figure a
  class. *Proposal:* the descriptor states each supply class's cap, which
  `DescriptorTest` holds to the least of the voltage figures that a
  supply bounds, and the figures move to the sign-off file; or the
  voltages in a file of their own, which every simulating program loads
  with the models.
- **The sign-off checks' program carries every PDK's descriptor**
  (!283, !313). `//ic/ledare/layout/signoff:report`, which every layout's
  `_signoff_report` action runs, is one program for every block, so it
  depends on both descriptors, as DRC's and LVS's tools carry both PDKs'
  decks, and since 6c (!290) on both PDKs' sign-off files too, whose
  unchecked hazards its report lists and whose well bias it reads: an edit
  of a value in either descriptor or either sign-off file reruns every
  layout's sign-off action on both PDKs, about a second each, and since
  !313, which compiles them, an edit of a comment its compile alone.
  *Proposal:* the program a target per PDK, or the PDK's files an input
  of the action rather than of its program, so that an edit of one PDK's
  reruns its own layouts' actions alone.
- **Nothing says which of a run's actions ran, by mnemonic** (!282, !313).
  Showing that a change simulates nothing again, as the merge requests of
  proposals/done/signoff.md did, means telling the solver actions
  (`LedareSimulate`) that ran from the cache hits. Bazel's summary counts
  processes, not by mnemonic, and its `--execution_log_compact_file` is a
  zstd stream of `ExecLogEntry` messages (Bazel's
  src/main/protobuf/spawn.proto), which no tool here reads; 6a decoded it
  with a script outside git, which found 420 `LedareSimulate` that ran, in
  the 21 sky130A pools whose supplies changed and none of gf180mcuD's. An
  action that the local action cache satisfies isn't in the log at all, so
  once a branch's own builds have run, its log says nothing of what a
  merge reruns; and after the shared disk cache was deleted, what ran in a
  branch's build was what the cache had lost as much as what the branch
  changed. 6c (!290) built the 49 electromigration pools at the base and
  at the head with `--nouse_action_cache`, each spawn then logged with its
  digest, and compared the two sets: 1,175 of 1,225 solver actions the
  same, the 50 others the resistor-load preamplifier's, and every
  planning, merge and layout action new. !313 decoded it again, from the
  wire format by hand, as no protobuf is installed on the host, for each
  of ten builds of every sign-off table: five edits before and after.
  `--execution_log_json_file` gives each spawn's mnemonic as JSON that
  stock Python reads, which !313's review used instead. A diff of two
  checkouts' `bazel aquery --output=jsonproto` says nothing of what
  reruns: its `actionKey` is of an action's command line and its inputs'
  paths, not their contents, so !337's 944 planning actions, whose
  runner's code changed, kept their keys; and a cache hit's spawn in
  either log carries the hit's time, not the action's, so the time that a
  merge reruns comes from an earlier run's means. !337 built 50 table
  checks in two fresh output bases, main's and the branch's, after `bazel
  clean`, each from the disk cache in under two minutes, and compared the
  compact logs' spawns by digest and by their outputs' digests. !315 put
  the action cache to use as well: it built three blocks' tests at the
  base in a fresh worktree, every spawn a disk cache hit, and then at the
  head in the same output base, whose log lists only the actions whose
  keys changed, since the action cache satisfies the rest. The base's JSON
  log was 12 GB for 14,345 spawns, mostly their inputs' lists, which a
  script read one object at a time. The action cache does so only under
  the base's `--disk_cache`: !322's head, built with `--disk_cache=` after
  a base built from the disk cache, ran all 11,828 spawns again, a 10 GB
  log; built back to the base, with `--disk_cache=` both times, it ran
  the 248 whose inputs differ. *Proposal:* a binary in tools/ that
  summarises an execution log, the JSON one or the compact, by mnemonic
  and target, what ran and what a cache satisfied, with their time, and
  compares two logs' spawns by digest, which a merge request's "what
  reruns" cites.
- **Which requests a change makes new is in the pools' outputs, which no
  tool compares** (!285). A pool's results are named by their requests'
  hashes (`<pool>_simulations/results_<stage>/<hash>.binpb`), so the
  result names of two checkouts' pools, the base's and the branch's, tell
  which solver requests are new without an execution log: !285 found its
  90 in the six logic pools whose activities' drivers changed, and every
  other pool, 186 of them, the same. Its full run's JSON execution log was
  lost, as Bazel writes it only when the command ends, 2 GB for 98 tests.
  *Proposal:* a tool in tools/ that compares two output trees' pools by
  their results' names, which a merge request's "what reruns" cites
  beside the execution log's summary by mnemonic.
- **Prose in a check's program reruns the check** (!288). 7b changed no
  code of the voltage check's action, but its module docstring said that
  the activities weren't judged yet, so correcting it reran all 49 voltage
  reports (145 s), where the listings and the test's verdict rerun tests
  alone. !321 left one so: drc_check.py's docstring says that the DRC
  test is reading.py's `drc`, which is answers_reading.py's now, as
  correcting it reruns every DRC action. *Proposal:* a check's program's
  docstrings say what the program measures, and what a test makes of it is
  said in the test's library and in decisions/verification.md, which no
  action loads; drc_check.py's corrected with the next change that reruns
  DRC.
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
- **A golden keeps each error in full, so a message's wording changes
  it** (!229, !230). Rebased onto main, the Miller OTA's size-variants
  golden changed twice in wording alone, !219's `Rows:` listing and
  !222's frame names, 7 of its 24 entries each time and every hash the
  same; each took a run with `--update` and a fixup of the commit that
  adds the golden. !230's "places in the rows", where the message said
  "in the plan", changed 30 entries of nine size-variants goldens.
  *Proposal:* the golden keeps an error's first paragraph, what can't
  hold, and leaves the placement's listing out.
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
- **A sweep doesn't reuse simulations that Bazel cached** (!188, !210).
  `Sweep.tests` and `--tests` select tests at their spec's conditions;
  sweep-specific conditions were rejected in decisions/specs.md,
  "Sweeps". The sweep doesn't reuse simulations that `bazel test`
  cached: the resistor-load preamplifier's load sweep took 16 minutes for
  three lengths, three at once, one of them the parameter file's, whose every
  figure its spec's cached reports already had (!210). *Remaining
  proposal:* reuse Bazel's prepared results where the sweep requests
  the same simulations.
- **Gaps outside a block's parameters need layout overrides to be
  swept** (!193): they are layout code now that the OTA's `routing_gaps_nm`
  is gone, and a sweep varies parameters. Each
  variant took a patched layout, 2 to 3 minutes. A gap between frames
  that a block's parameters state can be: the Miller OTA's
  `compensation_gap`, five values through extraction in 22 minutes
  (!229). `--layout` already selects another generator for a whole run.
  *Remaining proposal:* a layout override per variant, or a target that
  extracts coupling only.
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
- **An edit of a limit that only the spec's tests read replans every
  check that reads the use's requirements** (!323). The electromigration,
  voltage, resistor current, preferred current and high-voltage wells
  checks and the symmetry test read a block's built requirements, for the
  use's lifetime and for the spec's hooks, which may read any field (the
  inverter's activity reads its `rate` and `load`), so an edit of a value
  that none of them reads replans their pools and reruns their reports.
  Changing the voltage divider's `max_ratio_3sigma` on gf180mcuD, which
  `test_ratio_spread` alone reads, reran 108 actions of its four gf180mcuD
  targets, 135 s at a load of about 15: 44 planning actions of the spec's,
  the symmetry test's and the electromigration pools, 28 merges, 8 spec
  reports and 24 reports of the six checks, and no simulation.
  *Proposal:* those checks take the testbenches of the spec's hooks and
  the use's lifetime, which an action of their own builds from the
  block's code and its requirements, as the entry above proposes for the
  circuit.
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
- **A change to how a Monte Carlo sample is netlisted redraws every
  layout, and reruns every LVS and extraction** (!319, !322). A block's
  code imports the spec library, through its spec module, and the library
  imports the simulator and the netlister, so each block's
  `name_layout_generator`, and each check's program that imports the
  block's code, carries ic/ledare/spec/conditions.py, sim/simulator.py,
  sim/netlister.py, sim/mismatch.py and the spec's measurement_pb2.py
  (which conditions.py imports for `Condition.proto`); and LVS's and the
  extraction's programs import the netlister through layout/dummies.py,
  for the schematic's netlist, where a sample's dealing lives too.
  So !319, whose estimate a sample's netlist deals,
  redraws all 57 layouts and reruns their LVS, their extractions and the
  seven check reports that import the block's code, on both PDKs, though
  nothing drawn or measured changes: in its runs, a layout took 6.4 s, an
  extraction 2.8 s, an LVS 2.6 s and a symmetry report 4.2 s, beside
  planning's 3.3 s and merging's 2.7 s an action. !322, which leaves a
  declined estimate's units undealt (netlister.py, mismatch.py) and
  changes the runner, reran the same kinds again, with byte-identical
  outputs: 248 actions, 607 s, for three blocks on both PDKs, about 2.2 h
  projected over the blocks. It moved the report's own messages out of
  what block code imports, as block code writes only what
  measurement.proto holds, so that a field of the report reruns no layout
  and no check of one; the dealing stays in block code's closure.
  *Proposal:* a sample's dealing in a module that the simulator imports
  and the netlister takes as an argument, so that a change to it reruns
  planning and the reports alone.
- **Each check that reads the pool is a tool of its own in every block's
  package, each with a runfiles tree** (G2). `_POOL_CHECKS` gives every
  block a `py_binary` per check and PDK (ledare.bzl,
  `<block>_<pdk>_<check>_tool`), whose runfiles hold the block's code, the
  check's program and the PDK's files, a tree of links each; G2's two poly
  checks add two per block and PDK. During G2, a build of every block's
  checks, beside other builds, ran the filesystem out of inodes; a fresh
  output base and `--noreuse_sandbox_directories` let it finish.
  *Proposal, a later step:* one tool for the checks that read the pool
  beside the electromigration check, which runs a check's program by its
  key, so that a block's pool checks share one tree. It goes against
  decisions/verification.md's "A report is in a file that only its readers
  load", by which each check's program holds its own check's code alone,
  so that an edit of one check reruns no other's actions: the user's to
  weigh.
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
  (!238, !313). The descriptor, since !313 its compiled binary, is in the
  runfiles of each block's layout generator (`name_layout_generator`
  depends on `//ic/ledare/pdk:<pdk>_descriptor`) and of the spec runners,
  and LVS's and the extraction's tools depend on both PDKs
  (`//ic/ledare/layout:lvs` and `:extract`), so a change to any field, or,
  until !313, to a comment, draws every block's layout on the PDK again
  and reruns its spec checks, and every block's LVS and extraction on both
  PDKs, though nothing drawn changes. !238 changed both descriptors, and
  then sky130A's comment that cites its MIM plate's resistance; !255 gave
  each MOSFET corner its passive corners, and so drew every layout and
  reran every DRC, LVS and extraction on both PDKs again, though no deck
  at typical passives changed; !275 moved the tap distance and the
  electromigration limits into `signoff` and answered its other hazards;
  step 4 (!279) added Magic's antenna check to sky130A's `verification`
  and `MagicAntenna` to pdk.proto, and so drew all 49 layouts again and
  reran every check and pool's planning on both PDKs, though only DRC
  reads it; and each later step that answers a hazard (5 to 8) edits both
  descriptors again. *Proposal:* each tool reading the part of the
  descriptor that it needs, which a build step extracts from the compiled
  descriptor, as the estimates' readers do (decisions/pdks_and_tools.md,
  "A program reads the part of a PDK's file that it needs, ..."), and
  LVS's and the extraction's tools their process's alone; the descriptor
  keeps its form. The rows read the tap distance (`Tech.tap_distance`),
  so a layout's part holds it, and an edit to any other hazard of steps 4
  to 8 would then draw no layout again. 6c (!290) moved the answers that
  only checks and tests read into a sign-off file of each PDK's; since
  !313 programs load the descriptor compiled to a binary proto
  (decisions/pdks_and_tools.md, "A PDK's descriptor and sign-off file are
  compiled to binary protos, ..."), so that an edit of a comment reruns
  its compile alone; the rest stands for an edit of a value. !335 added
  a resistor class to gf180mcuD's descriptor and a message to pdk.proto,
  which every program but the solver kernel imports: 6,980 actions
  reran in a run of every test, 6.6 h of action time, 2.6 h of it the
  tests', every layout (67), DRC, LVS, extraction, layout check and
  planning on both PDKs and every Monte Carlo solver action on
  gf180mcuD (1,049, 0.52 h), whose copy of the models changed; no
  extracted part spares a program whose own code changed. Of a class's
  readers, all but DRC read the resistor classes (the layouts, LVS's
  netlister, the extraction's heads, planning, and the voltage, resistor
  current and matched cuts checks), so a DRC part, 0.059 h there, is
  what an edit of a class alone would spare.
- **A solver action costs a third of a second beside its session**
  (!267). A profile of the OTA's electromigration pools, their solver
  actions run again (`--modify_execution_info=LedareSimulate=+no-cache`),
  gave each action 0.33 s more than its kernel's process, at a load of
  22: 0.1 s making its sandbox, which links the kernel's 1,966 runfiles
  and, on sky130A, the models' 908 files, and the rest prefetching its
  inputs and recording its output. That is twice a gf180mcuD session,
  0.17 s, and before !267 a quarter of the action time of the blocks'
  sessions of operating points. *Proposal:* measure what reusing sandbox
  directories, or the models as fewer inputs, saves a solver action.
- **Planning a pool costs more than its operating points** (!267).
  Rebuilding every pool of the blocks after a change to preparation.py
  took 5,470 s of planning (1,155 actions, 4.7 s each at a load of 30 to
  50) and 1,525 s of merging, where their 2,152 sessions of operating
  points and AC analyses take about 3,000 s; each planning action imports
  the block's code, its PDK and the spec's machinery, and builds every
  bench. *Proposal:* profile a planning action, and plan a pool's stages
  in fewer processes where its stages are few.
- **The electromigration check's report program is its pool's planner**
  (!299). `<block>_<pdk>_electromigration_plan_tool`, main.py, both plans
  the pool and writes the report, so the planning action's inputs are the
  whole check's program: an edit of how the report measures reruns every
  block's planning, 59 pools of three stages, though the requests come out
  the same. 6d folded the checks that read the pool into one program's
  shape, pool.py, but kept the electromigration check's own 55 lines of
  it, the spec built from the arguments and the pool's binding, as pool.py
  in the planner would make any later edit of the readers' shape rerun
  every planning action too. *Proposal:* first, the cheaper half-step: the
  spec built from the arguments (`_import`, `_spec_class`, `_spec`, about
  35 of the 55 lines) in a module of its own that pool.py imports too,
  which reruns every planning action once on merge and nothing after, as
  the binding and the command line stay apart. Then a planner of its own,
  a `plan` command whose program holds the pool's library (`:simulation`)
  and conditions alone, beside a report program in pool.py's shape; it
  reruns every planning action once, and then an edit of the check's
  networks or report reruns its reports alone.
- **A change to the simulator lays out every block again** (!267). A
  layout action's tool has the block's code, whose benches import
  ic/ledare/sim/simulator.py, so changing the simulator reran the 47
  layout actions, whose cells were the same. It reran their LVS reports
  too, which came out the same, but through the LVS tool's own
  dependence on the simulator (the next entry), which a layout tool
  without the benches wouldn't stop. *Proposal:* a layout tool without
  the block's benches and spec.
- **No tool says what a change reruns** (!280). A merge request of the
  sign-off chain says what it reruns on merge, measured by hand: !280
  built the targets that the change could touch, the branch's first
  build of them, so that the shared disk cache held main's results and
  not the branch's, with `--execution_log_json_file` (1.6 GB of JSON for
  98 tests), and counted the spawns that ran by mnemonic with `jq`; a
  second build of the same targets logs action-cache hits as nothing. cquery's paths from a
  program to a changed file say what may rerun, not what does: a
  regenerated proto whose output is the same reruns nothing after it.
  *Proposal:* a tool, `bazel run //tools:reruns -- <targets>`, that
  builds them with an execution log and prints, by mnemonic, the spawns
  that ran and those that the cache served, for a description to quote.
- **A comparator's sweep is its electromigration solve's** (!269). With
  its sessions shared, a StrongARM variant whose layout alone changes
  still took 57 s of its 68 on sky130A at four workers: its 60 transients
  took 16 s of wall time, and solving each net's networks over every
  activity's period at the 75 conditions about 50 s, which a variant's
  layout changes. The StrongARM's report action on sky130A takes 56 s
  (131 s before !333), and of the folded cascode's 44.6 s in process the
  figures over the periods take 31 s (`figures.over_periods`). *Proposal:*
  cut those figures further, as a sweep of a comparator's wires repeats
  them at every variant.
- **A sweep forks its workers from a process that may hold threads**
  (!269). `_check_in_pool` forks (`multiprocessing.get_context("fork")`),
  and a sweep test's process that has simulated with threads before warns
  that fork may deadlock the child (Python 3.12), as a lock that a thread
  held at the fork stays held there. A variant now takes what it shares
  with the others from its task (`_Sharing`), not from what its worker
  inherits; but the run's lock on its output reaches the workers by the
  fork, and sweep_test counts their simulations by a patch that they
  inherit. *Proposal:* the "spawn" context, once every worker's state
  comes with its task, and its start's cost measured.
- **What a pool's actions cost is in no report** (!250, !253, !254, !267).
  Measuring the sky130A pools' CPU took the build event protocol's
  per-mnemonic metrics (`--experimental_record_metrics_for_all_mnemonics`,
  their `LedareSimulate` user and system time) and the execution log's
  wall time per action, one pool built at a time on a cold cache. !253
  ran the kernel on a pool's requests one at a time in a scratch binary,
  which times each session alone and outside the sandbox, and compared
  each with `main`'s by writing its deck back as `main` wrote it. A pool
  that the cache served leaves its requests' directories (`requests_<n>`)
  empty, as Bazel downloads a cached action's outputs only for the
  top-level targets (`--remote_download_outputs=toplevel`, its default,
  also from the disk cache), so that took `--remote_download_outputs=all`;
  and counting the requests of every pool takes a build of them all, as
  only planning knows them. A pool whose sessions were cached ran them
  again with
  `--modify_execution_info=LedareSimulate=+no-cache` (!254). !267 fetched
  every pool's requests alone, 793 MB for the blocks' 192 pools, with
  `--remote_download_outputs=minimal` and a `--remote_download_regex` of
  their `requests_<n>` directories, and timed a third of 9,064 sessions
  of operating points and AC analyses, the 6,912 before and the 2,152
  after, shuffled together, to extrapolate.
  A pool's directory in bazel-bin can keep an earlier build's files beside
  its action's (`results_0` held 20 where its stage simulated 5), so a
  script reads the files that the plan names.
  [Measuring a pool](../simulations.md#measuring-a-pool) describes the
  available logs and how to fetch cached requests. *Remaining proposal:*
  a tool that times a pool's requests.
- **A pool plans every stage, also with nothing to simulate** (!238).
  `_pool` (spec/simulation.bzl) makes a planning action for each stage
  and one more, each importing the block's code and its PDK, and a
  merge after each, whatever the planner finds: the electromigration
  test's pool plans three times for a target whose `unchecked` names
  `electromigration`, which `ledare_block` knows when its BUILD
  file loads, as the symmetry test's does for a block without matched
  groups. *Proposal:* no pool, and no manifest in the test's arguments,
  for a target whose opt-out says that its check simulates nothing.
- **Spacing conflicts show only after a full draw** (!192): `expand`
  and explain lower nothing. One took 10 minutes to find.
  *Proposal:* check at `expand` the spacings that the contacts fix.
- **The lowering keeps much of its work in one large function** (!188).
  At !188, `lowering.py` had about 2,770 lines, `_lower` about 1,140 of
  them; a rebase conflicted in five places. *Proposal:* split the lowering
  into stages.
- **`measure_entering` holds two checks in one loop** (!255). The
  electromigration check's DC states and its activities are recorded in
  one 250-line function, component by component, through `solve` and
  `record`; !254 and !255 changed it at once, and rebasing !255 on !254
  took rewriting both calls by hand. The activity's call solves a unit of
  current into each region, and two regions can enter a component alike
  (none at all, where every contact of each is on the exit), which
  !255's deduplication of repeated vectors would have merged into one
  column had `solve` not returned each vector's column. *Proposal:*
  a function each for a DC state's figures and an activity's, which take
  a component's solutions, so that a change to one leaves the other.
- **A solver action's start outweighs a session on gf180mcuD** (!249).
  Each session of a pool is an action of its own (`_solve` in
  ic/ledare/spec/simulation.bzl), most of whose time on gf180mcuD is the
  kernel's start, Python and its imports, not ngspice's, so the
  electromigration check's sessions cost several times the proposal's
  estimate (done/electromigration.md, step 3, gives the figures); on
  sky130A, whose sessions took about 7.7 s of CPU (step 4), it didn't
  matter, and since a deck loads a corner's sections alone (!253), a sky130A
  session's loading, about 1 s, is still six times the start, about
  0.15 s. A Monte Carlo sample on gf180mcuD was a session of its own,
  most of whose time was the start, in about 10,000 of a full build's
  20,000 sessions; !253 simulates eight to a session there, as on
  sky130A, which made five pools' 280 Monte Carlo actions 37.
  *Proposal:* if gf180mcuD's pools' cost comes to matter, a solver action
  that runs several of a stage's requests, trading a request's own cache
  entry for fewer starts. Since the kernel became a Rust program
  (decisions/netlists_and_simulation.md, "A solver action runs the kernel
  alone, ..."), it takes 3 to 8 ms of a session where Python took 160 to
  220 ms, and its sandbox links 11 runfiles where it linked 1,928; what
  remains of the action's own cost is Bazel's.

- **An electromigration report keeps one wire a layer** (!254). For
  each net's layer it keeps the wire nearest its limit, with the figure
  that puts it there, so where a one-way strap of a layer is nearer its
  limit than a wire whose current reverses, the reversing wire's
  bidirectional figure is in no report: the inverter's output, whose
  drains' straps carry one half of the period each, showed only its
  averages, and checking the bidirectional figure took a test's wire of
  its own. *Proposal:* the report keeps each figure's worst of each
  layer, beside the layer's worst.
- **Showing that a change moved no block's figures takes a script**
  (!256, !261). Step 6 was to leave every leaf block's electromigration
  figures as they were; showing it meant copying the 49 targets'
  reports out of `bazel-testlogs` before and after, and comparing them
  in scratch code, as the reports are test outputs, not build outputs.
  Moving the check into a package of modules (!261) took it again, for
  the 58 targets of the blocks and of Ledare's own tests, byte for byte.
  Making the checks report actions (!277) took it once more, the 24
  reports of three blocks' four checks against the old tests' outputs,
  with the fields that only a test marks now left out.
  *Proposal:* a tool that compares two runs' reports of a check, target
  by target, within a tolerance, and lists what moved; with the reports
  build outputs since !277, a rule that compares them with the target
  branch's.
- **`bazel run` of a test skips the `--test_env` that caps its threads**
  (!271). .bazelrc caps BLAS and OpenMP to one thread for `test` alone, so
  running an electromigration test's binary with `bazel run`, to see a
  check that ran past its test's limit, took up to 31 threads in numpy's
  BLAS, at a load of 30 on a shared machine. The checks run in report
  actions since !277, which get the caps from their environment
  (`single_cpu_action`), and the sweep's program caps its own
  (ic/ledare/threads.py), but a test's or a check's program run by hand
  doesn't. *Proposal:* their main modules hand their command lines to
  `threads.run`, as the sweep's does, with the next change that reruns
  them anyway: a check's program is its report actions', and for the
  symmetry and electromigration checks its pool's planner too, and a
  test's program is every test of its kind's.
- **An activity's electromigration test grows with its period's times**
  (!271). The check takes each cross-section's current at every time of
  the period (`figures.over_periods`), so the folded cascode's slewing at
  the settling test's resolution, 2,000 times a period, ran past its
  test's 60 s, its check 7 min alone, where at a 200th of a phase, whose
  figures were within 0.01, its test took 54 s; the comparators' six
  activities took 32 to 69 s, and four blocks stated their test medium
  (`electromigration_size`). Since !277 the check runs in a report action,
  which has no deadline, and its test only reads the report, so nothing
  but Bazel's progress lines says that a check grew. The folded cascode's
  report action takes 68 s (159 s before !333), the StrongARM's on sky130A
  56 s (131 s), the figures over the periods still the most of it for an
  activity. *Proposal:* weigh the times a period takes against its
  figures' accuracy before more blocks declare activities.

- **No report gives each wire's figure by what drew it** (!272). An
  electromigration report keeps each layer's worst wire, and those over
  their limit, by where they are, so weighing a width per column or row
  took a scratch probe on every block that states a width: it read every
  cross-section's worst figure from the check (patching
  `measure.layers`), matched them onto the lowering's drawn segments by
  their rectangles, and narrowed named segments by patching
  `lowering._widths`, to find which stated wires carry much less than
  their width is for and what narrowing them saves. *Proposal:* a tool,
  beside explain, that gives each routed segment's and via's worst figure
  by its routing name and its picture's cell, at its width and at its
  layer's least, and each via's cuts and what one cut would carry.

- **A pool's results are read only through the check's internals**
  (!273). Reading the electromigration pools' terminal voltages took
  the probe a reader of its own:
  - It parses each test's file of arguments and resolves its runfiles
    by hand (since !277, the report action's arguments name the pool's
    files, by their paths). An empty tree of results has no runfiles,
    which `Results.from_runfiles` skips and a reader must skip too.
  - It builds the spec through `main._spec` and binds `catalog`.
  - It reads each bench's `_prepared` data, and the nets `n<k>_<t>` and
    `metered<k>_<t>` by `operating_point._flat_devices`' order.

  Every measurement of a pool is there, but nothing outside the check
  can ask for it by name. *Proposal:* a public reader that gives a
  target's pool as its benches with their prepared data, from the
  report action's arguments; the voltage check's readers (done/signoff.md,
  step 6) are its first users.

- **An action's CPU time is in no log** (!277, !313). Measuring what
  making the checks report actions cost took `--run_under=/usr/bin/time`
  for the tests, and for the actions their command lines from `bazel
  aquery`, rerun by hand under `/usr/bin/time` in the execution root, in
  scratch code: the execution log gives a spawn's wall time and peak
  memory, not its CPU, and a cached test's time is its first run's, at
  that run's load. !313's 149 report actions that an edit of gf180mcuD's
  sign-off file reruns took 425 s, 720 s and 310 s of wall time in three
  builds, the same actions, beside other builds, at loads of 20 to 26 as
  each began. *Proposal:* a tool that runs a target's actions of the given
  mnemonics again under `time`, outputs aside, and prints their wall and
  CPU times.
- **A macro's checks when a BUILD file loads have no tests** (!278).
  `ledare_block` and `ledare_variant` `fail()` while the BUILD file
  loads on a malformed attribute (`_processes`, `_check_children`,
  `_check_known`'s reasons), and an analysis test, which
  `fails_to_build_test` is, can't expect a loading failure, so no test
  held their cases or their messages. listing.bzl's `listing_problems`
  returns its problems, which `check_listing` fails on, so skylib's
  `unittest` tests each case of `known_violations` and `unchecked`
  (`//ic/ledare:listing_bzl`), with a table of checks of its own for a
  form that no check has yet (a check without a figure). *Proposal:*
  the macros' other loading checks return their problems too, each
  tested so.
- **A tap row adds a resistor network to its net that carries next to no
  current** (!287). Extraction gives every net between devices a resistor
  network ("Extraction keeps every resistor", verification.md), a tap
  row's rail and contacts among them, though the contacts carry only the
  well's or the substrate's current, which the models leave at nothing,
  and a rail that no source straps to carries only what flows along it
  beside the rails that its columns also join. On sky130A the low-offset
  OTA's two new tap rows, 85 µm long, added 3,696 resistors between them,
  about 1,850 each: vdd's network grew by 43 % and vss's by 46 %, the
  netlist by 28 % (16,962 resistors against 13,266), and its spec's 74
  solves after layout took 1,780 CPU-s rather than 1,180, the longest
  128 s rather than 125 (as the disk cache recorded them, at other
  loads). A third tap row, above the bias transistor, would have added
  1,687 more for a margin of the tap distance, so it went. Each of step
  5b's other merge requests adds tap rows as long as its rows, and pays
  the same. *Proposal:*
  extraction joins the contacts of a tap row that no source straps to into
  its rail at the nodes where its columns land, rather than giving each
  its resistors, as they carry no current of their own; or a figure of
  what a layout's extracted networks cost a solve, which its author sees
  beside its area.

- **No tool writes a block's listing from its reports** (!292). When 7c
  changed the voltage listing's form, from an entry per item to one per
  node, the five targets' constants had to be written again from what
  their tests print: the BUILD files had first to load, so each constant
  took a placeholder node, the ten voltage tests ran and failed, and a
  scratch script pasted the entries that each printed into its constant.
  A qualification table had `bazel run :<block>_qualification_table --
  --update`, while the tables were in the source tree; a listing has
  nothing alike, though every check that holds a figure prints what to
  list. *Proposal:* a `bazel run` target per block that writes a check's
  entries into the block's constant from the built reports, as the
  qualification table's did into its file.
- **Nothing draws a block's committed sweeps** (!300). The
  resistor-load preamplifier's bias sweep (sweeps/bias.txtpb) compares
  its circuit with 16/1 µm bias devices, whose layout sky130A's 6 µm
  refuses; only its layout test, which happened to draw the same size,
  showed it. A sweep reports a variant's refused layout and goes on, so a
  rule or a figure that refuses one leaves the file in the block's package
  as it was, and its README's account of it wrong, until someone runs it.
  *Proposal:* a test per block that draws each variant of its committed
  sweeps' files, as its golden test draws its targets, with nothing
  simulated.
- **A band inserted in a picture re-pins its framework test by hand**
  (!301). `miller_ota_picture_test` pins point names relative to the band
  above them ("via.B.tail+2" became "via.B.well_mid+1"), its techniques'
  brackets by line, the edit tools' report by line and name, and the
  lowerings' count, digest and gaps: four constants for one tap row,
  each re-pinned from a failure that shows only its first difference, and
  `DRAWS`' from a print added to the test, as its failure stops at the
  first of its five assertions. *Proposal:* `--update` for a picture
  test's pinned constants, as the goldens have, printing them to paste.
- **A record's verdict goes stale without a word, and its run names no
  commit** (!302). The mirror bank's qualification record said that
  its 7.2 µm point met its output range after layout, from a run on
  2026-10-26; on main before the cap, at the same 1.98 V, its four outputs
  left their band below 0.8 of the supply at ff and fs, -40 °C, 1.552 to
  1.5838 V against at least 1.584 V. A flat output current leaves its
  band where a small change of it moves the edge far, but it isn't the
  DC sweeps' tolerance of !231 either: main of 2026-10-28, before it,
  fails alike. Nothing says which change it was: the record gives a date,
  the sweep's report no commit, and each guess costs a worktree at a
  commit, a cold build there and a run, five minutes each for one point.
  *Proposal:* a sweep's report and table name the commit that they ran
  at, and the record quotes it, so that a change to the simulator or a
  solver's options can list the records whose runs it predates.
- **A README's figure doesn't name the report that it quotes** (!302,
  !306).
  Refreshing the sky130A figures that the cap moved meant reading every
  README for figures of the tests that state a supply, most of which
  don't name it ("worst over PVT", a table of results), and matching each
  with the reports' evaluations by condition, which the datasheet doesn't
  print, as it gives each expectation's worst alone: three agents each
  wrote a scratch parser of the reports' textproto, and one of them took
  a condition's own assignment (a common mode, `code_transition`'s index)
  for the value, which another caught. The match found figures stale for
  other reasons, which nothing had flagged: the current DAC's error at
  500 ns, worst at 0.9 of the supply, and its gf180mcuD column; the Monte
  Carlo figures of the Miller OTA's "Matching" and of the double tail's
  and the mirror bank's records, since the samples were dealt by device
  (!191); the mirror bank's smallest margin, of the wrong output; the
  power switch's worst drop's condition. 8b-3's refresh of the voltage
  divider's record and README, whose units moved, took another scratch
  parser of its sweep's report, for the ratio errors and resistances that
  the sweep's table prints to three figures and the record to four
  decimals of a percent, and a scratch reader of its GDS for its pins'
  sizes, which no report, golden or test's output gives. A README's table
  of current results is checked against no report. *Proposal:*
  `datasheet --label`, each evaluation of an expectation with its
  condition; each figure of a README's table naming its test, label and
  condition, so that a check can compare it with the report; and a
  golden's entry naming each pin's layer and rectangle. (A README's table
  generated and checked, as the qualification table was, would conflict
  between merge requests as the tables did, which left the source tree
  for it: decisions/verification.md, "Ledare renders every block's and
  variant's sign-off table, ...".)
- **A sweep of one variant simulates four conditions at a time** (!304).
  `--workers` defaults to 4, each variant's, whatever the machine: 8b-4's
  sweeps of the Miller OTA's and the folded cascode's lengthened pairs, one
  variant each through layout, DRC, LVS and every post-layout test, ran 4
  simulations at a time on a 32-way machine until restarted with
  `--workers=28`, when they took 1.3 and 1.7 minutes. *Proposal:* the
  workers default to the CPUs that the variants at once leave, as
  `--jobs` defaults to what the CPUs and memory allow.
- **A `schematic_only` sweep fails every test of a variant whose layout
  doesn't draw** (!303). A spec that measures its layout (`test_area`) has
  the sweep draw it, and where it can't, every test of the variant fails
  at its preparation, its schematic's too: 8b-2's probe of the
  preamplifier at L = 0.56 µm, whose picture can't draw it (two columns at
  one x) or whose rows the tap distance refuses, lost all 152 of its
  tests' conditions, which a second sweep that named the tests but the
  area's (`--tests`) measured. *Proposal:* a `schematic_only` sweep
  reports a layout that doesn't draw as the failure of the tests that
  measure it, and runs the others.
- **`cquery rdeps` over the blocks' packages gives the whole closure,
  then crashes** (!305). Confirming that a change of table.py reruns only
  the tables' binaries and checks meant asking which targets depend on
  it. `rdeps(<the 23 packages' :*>, //ic/ledare/layout/signoff:table)`
  needs `--keep_going`, as the DAC comparator's `name` and the fixtures'
  deliberate failures fail analysis (!286's entry), and with it printed
  7,587 targets, abseil's among them: the universe's closure, not what
  depends on table.py. The same over three block packages that analyse
  cleanly then failed with Bazel's IllegalStateException, "query-requested
  node ... //ic/blocks/dac_comparator:dac_comparator ... was unavailable in
  the query environment graph", a target outside the query. What answered
  it was `deps(<the packages' :*> - <the tables' targets>) intersect
  //ic/ledare/layout/signoff:table`, empty, with the tables' targets'
  `deps` as the control that finds it. Step 9 (!307) met it again:
  `rdeps` over the current DAC's, the Miller OTA's and the StrongARM's
  packages named every test of theirs, their checks' too, as depending on
  the sweep's proto, where `deps(<test>) intersect //ic/ledare/sweep:*`
  found it in four tools' tests and the qualification tables' checks
  alone. !314 met it again, 7,530 targets over the blocks' packages,
  `//ic/ledare/...` and `//ic/framework_tests/...`, the host platform and
  `@klayout` among them. What named the actions that read the changed
  sources, over all of them at once, was two `aquery` steps:
  `inputs('<the changed sources>', deps(<universe>))`, whose RunfilesTree
  and PythonZipper actions name the binaries that hold them, and
  `inputs('<those binaries>(\.runfiles)?(/.*)?', ...)`, which names the
  actions that run them (236 report actions and 8 tests), as an action's
  inputs hold a tool's runfiles tree, not its files; with the reports
  byte-identical, nothing that reads them reran. !321 met a third way:
  `somepath(//ic/ledare/layout/signoff:high_voltage_wells_reading,
  //ic/ledare/pdk:signoff_py_pb2)` found no path, though signoff_pb2.py
  was in its runfiles: its report's proto imported signoff.proto, whose
  code py_proto_library's aspect generates on
  `//ic/ledare/pdk:signoff_proto`, to which `somepath` found it.
  *Proposal:* a script in
  tools/ that lists the targets of named packages that depend on a label,
  by that intersection a package at a time, or the actions that read a
  changed source, by those two steps, which a merge request's "what
  reruns" cites.
- **No tool says what a change to the rows costs every layout** (!308). 8c's
  cost table, every gf180mcuD layout's area and its matched cuts before and
  after, took a scratch program over each layout's cells, drawn twice, the
  "before" by emptying the matched set by hand, with its areas checked
  against the goldens; whether each was within its use's `max_area` was read
  from 15 requirements files. *Proposal:* a target that draws every layout of
  a PDK, a block's variants with them, and prints each
  one's area against its golden's and its use's `max_area`, and what failed
  to draw, with the layout's error.
- **A gradient figure below the solver's noise reads as a figure** (!308).
  The spec's gradient test reports the offset per unit of gradient however
  small, so a layout whose members' centroids are at one place gives a
  figure that is the solver's noise, which any change of the fingers'
  places moves: 8c's taller rows took the low-offset OTA's quads' threshold
  figure on gf180mcuD from 0.029 to 0.095 µm before layout, their centroids
  at one place before and after, and `ota_gradient_test`, which held the
  plain pair to a hundred times the quads', came within 1.24 times of
  failing on nothing that the quads do. It now checks the centroids and
  holds the quads under an absolute ceiling. *Proposal:* the gradient
  test reports its resolution beside each figure, from the step search's
  resolution and the solver's tolerances, so that a figure under it reads
  "within the noise", which a test or a table can hold to.
- **A sweep doesn't say what each phase cost a variant, or how many
  sessions it simulated** (!267, !269, !307). Step 9's brief asked whether
  the new columns cost a variant 10 % more and as many sessions. The
  sweep's wall times couldn't say: at a load of 4 to 24, two variants of
  the inverter on sky130A took 26 to 49 s with the same code, and the progress line
  times a variant to the second. What answered it was print statements
  timing each part of a variant, written for the measurement and removed
  (`volts` 0.1 to 0.2 s of a variant's 6 to 12.5 s), and strace counting
  ngspice's executions, which counted each session twice, its launcher's
  (tools/ngspice) and the binary's, until !307's review saw it: 25
  sessions a variant with the columns and without. The sweep's user and
  system CPU time surprised too: two variants of the inverter on
  gf180mcuD, 11 s of wall time, took 30 s of user time and 72 s of system
  time, at a load of 5, which nothing here explains. *Proposal:* each
  variant's report records how long each phase and check took, its
  sessions' count and execution time, and how many sessions it simulated
  and how many it read from the run's shared results
  (session_cache.py's `execute` can count both), which the progress line
  prints.

## Deferred

Tooling to author and edit pictures, which the user has deferred.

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
  side of a row's bundle ([routing_pictures.md](routing_pictures.md)),
  would draw the folded cascode's and the resistor-load preamplifier's
  quad's fingers at any count in the notation. The rows engine stated a
  crossing's style as a plan statement that parameters could set; a
  picture draws one, so the StrongARM's crossing on four tracks is a
  picture of its own, which a parameter of its own chooses
  (`output_crossing`), a field per technique that a block keeps.
  Authors wrote generators for their pictures in scratch code instead: four
  of them, two of about 600 lines and two of about 340 (!190, !192, !206,
  !210), for the current DAC's 58 lines and the resistor-load preamplifier's
  59, each with its overlay, each draft of the routing a change to the
  generator; one of 60 lines for the voltage divider's pictures, of five
  lines then (!213); and for !215's four pictures of ten lines (its dropped
  branch, 63b2c448), one that placed text at given columns, after four
  hand-typed drafts were refused; and one of about 100 lines that placed
  the voltage divider's gf180mcuD pictures' text, with their overlays, at
  given columns, through five drafts (!258). The edit tools insert,
  delete, move and swap columns but only insert and delete lines, so the
  resistor-load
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
- **The edit tools refuse an edit that moves one label's word past another's
  on another line**, though the expansion orders neither (!215). Which
  elements' columns overlap from one line to another is part of what an edit
  must keep (`columns_changed`), and a label's word counts as an element, a
  port's, a terminal's and an annotation's too, which no order of the
  expansion names. In the voltage divider's `UNITS2_1_SKY130A`, every
  insertion of a column from column 11 to 20, from just right of `vin`'s
  strap to just right of `R0.a`'s and `R0.b`'s words, is refused: `@vin↕`,
  beside the strap, overlaps `R0.a` and `R0.b` below it by one column, and
  the edit shifts one word and not the others (at columns 19 and 20,
  `R0.b`'s run moves past it too). So a word's length decides which edits
  are taken
  (!234): `@inp↕` in the Miller OTA's gf180mcuD picture, a column wider
  than `@inp`, which starts a column further left, made the insertion of a
  column at 92 acceptable, which the tools refused on main ("which
  elements face each other from one line to another"), and the picture
  test's pinned summary of the edits changed with it. *Proposal:* the
  words of ports, of terminals' labels and of annotations don't face
  (`Span.faces`), as nothing is ordered against them, keeping a
  collector's labels, whose columns its track's extent takes.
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
