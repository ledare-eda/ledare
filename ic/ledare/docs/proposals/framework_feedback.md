# Proposal: what building blocks taught us about Ledare, and the work in flight

Status: a list, not one design. It collects what the agents who built
!188 to !193, !206, !209 and !210 reported about Ledare itself (gaps,
footguns, error messages, ergonomics, tooling and docs), each claim about
the code checked against `main`, and the work that those merge requests left in
flight. Each item is small enough for a merge request of its own, or
names the proposal that holds its design. When one is done, remove it
here and record any decision in [decisions/](../decisions/); git keeps
this list's history.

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
  decided; nothing is built.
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
  lowerings rather than 40 for the folded cascode) are done; the solves
  that the lowering's queries and tie-breaks still make are left. What
  the authors met is under [Tooling](#tooling-and-iteration-time).
- **Gap 15, blocks beside blocks** (`Beside`, `PassiveStack`, `Access`,
  `Corridor`, `Route`): a picture draws one stack of native rows, and
  doesn't route capacitors' terminals. Its design,
  [composition.md](composition.md), is agreed (!197); its step 1, rows of
  resistors among a stack's rows, which a picture routes through their
  terminals' labels, is built (!209), and so is its step 2, the
  resistor-load preamplifier's picture (!210); the rest isn't.
- **The last block on the rows engine**, `miller_ota`, then deleting
  the rows engine's routing (routing_pictures.md, "Next", step 9). The
  Miller OTA (stacks side by side, its compensation's resistor and
  capacitor) waits on gap 15; the current DAC and the resistor-load
  preamplifier draw from pictures since !206 and !210.
- **Dummies at the current mirror's ends: deferred.** Its area limit
  was its reason for none. With `auto` gaps a mirror with a dummy at
  each end fits (50.4 µm² against 65.5 on gf180mcuD, 37.3 against 45.75
  on sky130A), and its README now says "Nothing that the spec measures
  rewards them". Whether to add them, there and in the other picture
  blocks' matched rows, waits until the work above is done.

## First

The order that this list suggests, by how often each bites and what it
costs:

1. **Test timeouts under load** ([Tooling](#tooling-and-iteration-time)),
   which every author hit: up to 137 spurious timeouts in one full run,
   about 3 hours lost by one author.
2. **Columns that move without a word under `auto`**
   ([Footguns](#footguns)): it can leave an asymmetric layout that only
   extraction catches.
3. **Tools to describe a layout and compare reports**
   ([Tooling](#tooling-and-iteration-time)): three authors each spent
   about 2 hours writing their own.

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
- **Two shapes of one net at one x that `draw` can't order** (!206;
  gap 18 in [routing_pictures.md](routing_pictures.md)). Where the proof
  lacks them apart, `draw` adds only the order that `Expansion.relate`
  finds from the two objects' extents in the picture, and an access's
  escape has none (only a collector's escapes take their collector's),
  nor has the notch that the lowering fills at a gate's access; so
  `draw` raises, whatever order the picture draws them in. Met in the
  preamplifier, and again in the current DAC, whose M0 drains, accessed
  below their rows with the gates accessed above at one x, cost two
  drafts; and in the resistor-load preamplifier (!210), whose
  reference drain, joined (`ref.sd↕`) to the replica's source facing it,
  which a collector takes too, the proof lacks apart from the collector's
  via on that contact, which a stub to the via replaced. *Proposal:* an
  access's escape and its notch take the access's extent, as a
  collector's escapes take the collector's, so that `draw` orders them
  as drawn; or gap 18's own.
- **Two runs that leave one terminal on one line are kept apart**
  (!210). The resistor-load preamplifier's loads' upper terminals each
  start two `m1` runs, to the other load's and to `vdd`'s strap at the
  cell's edge (`R1.a ─── R2.a────]───•`), which the expansion orders
  left to right as neighbours on the line, `m1`'s spacing apart, both
  within the terminal's window: a strip's head, 0.18 µm of window with
  one strip a load, can't hold them, and `drawable` refuses fewer than
  two strips a load by name. *Proposal:* runs that start at one
  terminal's label are one conductor there, with no order between them.
- **A PMOS-only block can't place a substrate tap** (!188).
  `place_rows` refuses `tap("vss")` where no NMOS row has `vss` as its
  bulk (`rows/checking.py`). A tap drawn by hand can't go before
  `place_rows` when `auto` gaps widen the rows (`Layout._widened`
  refuses shapes drawn before the rows), nor after `draw` beside the
  rows where a pin reaches the cell's edge (`finish`). The power
  switch's tap stands left of its rows, drawn after the routing, which
  makes the cell 2.5 µm wider. *Proposal:* a
  substrate tap row in `place_rows` whatever the rows' polarity, or let
  `_widened` move shapes tied to a row.
- **Coupling is coarse to control under `auto`** (!193, !210). Derived
  gaps put metal at its least spacing. The levers are a gap stated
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
  [routing_pictures.md](routing_pictures.md)). *Proposal:* spacing per
  layer or per channel, or let the lowering weigh declared sensitive
  nets when it places what is free.
- **A width is per net** (`width(nets, nm)`, !192). Widening the
  folded cascode's supplies also widened the two `m2` tracks that
  collect the mirror's and the lower sink row's sources, which needed
  the width only for their vias. *Proposal:* a width per column or per
  run.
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
  its own image, which nothing held on its axis. A column drawn beyond a
  row's bracket is ordered against the row only where nothing stands
  between them on the row's lines: the current DAC's left `vss` column
  (U) is ordered against each of its source rows, and its five columns
  right of them (V, D, A, B and C), past the rows' feeds to V, against
  none (explain's orders). In a draft with two more `vss` columns over
  the array, the lowering stood all five over the rows' right dummies,
  inside their brackets, 2.4 µm narrower than drawn, and `finish`, which
  checks the rows kept clear, passed: they carry the rows' own nets. The
  resistor-load preamplifier's `vss` straps, drawn left of the quad's
  tracks' ends, stand over the tracks, 1.3 µm in from their ends
  (!210): `m3` and `m2` share no layer, so nothing orders them.
  *Proposal:* explain lists the points that no constraint fixes, and the
  layout golden records the orders that `draw` completes, so that a
  changed golden says which order changed; and a column drawn beyond a
  row's bracket is ordered against the row on each line that it passes,
  past the feeds between them. The tools under
  [Tooling](#tooling-and-iteration-time) that describe a layout would
  show the rest.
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
- **After a spec's simulations fail to build, the last report stays in
  `bazel-testlogs`** (!210). A simulation action that times out fails
  the post-layout test to build, and its
  `test.outputs/spec_report.textproto` is then the last one that passed,
  of the layout before, with nothing to say so; one of this port's
  tables was read from such a report before the failure was seen.
  *Proposal:* a report names the GDS that it measured, by digest, and
  whatever reads reports for a README refuses one older than the layout.
- **An edit that the tools accept can break a rail drawn beyond its
  row's bracket** (!209). Inserting a column between a row's bracket and
  the rail's `m1` drawn beyond it leaves a blank there, which `expand`
  then refuses ("rail beyond its bracket is broken here"): `_across`
  (`pictures/editing.py`) grows a rail where rail stands on both sides,
  or a via at its end, and a bracket is neither. `landing_cases.py`'s
  BEYOND takes two such edits and `resistor_cases.py`'s CHAIN one, which
  `terminals_test` pins. The resistor-load preamplifier's first picture
  took its loads' rail on beyond its brackets to `vss`'s straps, which a
  column inserted after the bracket broke, failing its edits test; it
  lands on the rail's ends and feeds them on `m2` instead, as the current
  DAC's taps are fed (!210). *Proposal:* grow a rail across its row's
  bracket where it goes on beyond it.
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
- **A statistical test pinned tighter than its sampling error**
  (!191): `operating_point_test` holds a 100-sample sigma to about
  ±4 %, which such a sigma knows to about 7 %. !191 pins a value that
  its dealing makes deterministic instead. *Proposal:* derive such
  tolerances from n.

## Usability and ergonomics

- **Nothing helps write a large picture** (!190, !192, !206, !210). The
  edit tool checks, rules, inserts, deletes, moves and swaps; four
  authors wrote generators in scratch code for their pictures, two of
  about 600 lines and two of about 340, for the current DAC's 58 lines
  and the resistor-load preamplifier's 59, each with its overlay, each
  draft of the routing a change to the generator. The resistor-load
  preamplifier's redraws used the edit tools for none of them: one moved
  a line, its sources' track from next to the quad's rows to between its
  outputs' tracks, and the tools insert, delete, move and swap columns
  but only insert and delete lines; and a generator kept each side the
  other's mirror image by construction. *Proposal:* scaffold a picture's
  bands and header from the placed rows, a command that mirrors a
  region, and a move and a swap of lines.
- **Explain lists no resistor row's terminals** (!210; left open by
  !209). Its list of contacts, by which an author orders a picture's
  labels and columns, gives each transistor row's contacts and their x,
  but no row of resistors' terminals, whose x (the loads' at ±0.56 µm)
  the columns beside them stand against; this port printed
  `NativeRows.rows[...].contacts` in scratch code. *Proposal:* list a
  row of resistors' terminals as its contacts.
- **A column drawn beside a narrower row claims its width** (!210). A
  column drawn outside a row's brackets is ordered against the row, and
  `draw` checks the claim against the placed rows, so it must stand
  beyond the row's end at every size, where one drawn within them, of
  layers that the row lacks, may stand over it or beside it. The
  resistor-load preamplifier's `vss` straps, drawn first beside its tail
  rows, failed the bias sweep's longer bias devices, whose tail rows are
  wider than the quad, until drawn within their brackets. Its tail's
  columns, drawn beside the replica and landing on the tail rows'
  tracks, fail wherever the replica grows past those tracks' ends: at
  twice the pair's length (its size variants' golden) and at a tail
  ratio of 4, the proto's default (`0 >= 1.905 um`, the replica twice as
  wide). Its review found that and other ratios failing (2 at the tap
  between the tail rows, 16 at the replica's sources, which then have no
  middle contact), which nothing had said, so `drawable` now refuses
  every tail ratio and finger count but the parameter file's by name.
  `draw`'s error, or the lowering's conflict, says which claim fails;
  nothing says it before a size breaks it. *Proposal:* explain notes a
  column drawn outside a row's brackets that shares no layer with the
  row.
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
- **A layout's options in a parameter message that other layouts
  share** (!189, !190). `OtaParameters` serves both OTA layouts, so
  removing one layout's fields touched the other's files, and !189 and
  !190 conflicted in nine files. Neither layout reads an option from
  it now (those fields are reserved). *Proposal:* when a layout next
  needs an option, it gets a message of its own.
- **An option for native rows only has no place on `tap()`** (!188).
  `plan_test` requires every field of the plan's Python types, `Taps`
  among them, to reach the plan's proto
  (`test_test_plans_set_every_field_of_the_python_types`), so a tap
  row's settings split between `tap()` and
  `place_rows(rail_widths=...)`. *Proposal:* let a field be marked
  native-only.
- **The plan in a `LayoutError` leaves out rows of resistors** (!210).
  An error of native placement prints the rows as a `Stack` plan,
  numbering them, and the plan has no rows of resistors, which its proto
  can't hold: in the resistor-load preamplifier's, `rows[0]` is the tap
  below its loads, not the loads, so the numbers don't match the rows
  that `place_rows` was given (its size variants' golden, "bias
  fingers+1", before `drawable` refused it). *Proposal:* print native
  rows as `place_rows` takes them, resistors included.
- **The framework tests pin `draw`'s completed orders**, which change
  whenever the gaps' derivation does (!189). Low: they are pinned at
  the blocks' `auto` gaps now. *Proposal:* a command that pins them
  again after a deliberate change, as `golden_update` does goldens.
- **The analysis tests pin result paths by hand** (`spec_check_test.bzl`
  and three BUILD files, !191). *Proposal:* generate the expected lists.
- **The `Composition` test helper takes one overlay**
  (`pictures/testing.py`, !190). *Proposal:* allow several.
- **A picture doesn't show where `m2` tracks land over a row's narrower
  fingers** (!192), inside the row's outline, as in the folded
  cascode's cascode rows. *Proposal:* explain marks a track that lands
  over fingers narrower than its row's widest.

## Tooling and iteration time

- **Test timeouts under a shared machine's load** (all six, and !210).
  Small tests get 60 s, and simulation actions 300 s
  (`spec/simulation.bzl`): `resistor_preamp`'s post-layout sessions of 8
  samples take about 200 s and pass it when the machine is loaded; one
  timed out for !210 at a load average of about 30 on 32 cores, most of
  it the same build's other sessions, and passed when run again. A
  simulation action's timeout shows as its spec's test failing to build,
  not as a TIMEOUT, its cause (`Exit 124`, `LedareSimulate`) only in the
  build's output. `.bazelrc` sets no `--local_test_jobs`, and AGENTS.md
  gives no advice. Golden and matching tests take the block's size since
  !190. *Proposal:* a default or load-aware `--local_test_jobs`,
  timeouts measured per block, and advice in AGENTS.md.
- **The lowering's time, and the draws that repeat it** (!189, !190,
  !192). Gap 21 in [routing_pictures.md](routing_pictures.md) holds the
  measurements and the design; what the authors met and !200, !203 and
  !205 left: `draw` lowers the whole graph again for each pass of orders
  that it adds (`_completions`, since !205 mostly between diagonal
  neighbours), and places the rows again where their room doesn't fit
  (`_needs`), 19 lowerings for the folded cascode at `auto` (40 before
  !205), 10 at its gaps stated.
- **Little describes a drawn layout, and nothing compares two runs'
  reports** (!189, !191, !193, !210). The rows' gaps and places are in
  `Layout.describe()`, a golden test's `--dump` writes each drawing's
  box and description, and `Drawn` keeps how many lowerings `draw` took
  and how long, and the symmetry report every mirror comparison with its
  limit, but nothing prints them together, and there is no diff of spec
  or symmetry reports. Three authors each spent about 2 hours on tools
  of their own, and !210's author five more scripts: a spec report keeps
  the worst of each expectation, so a range (the outputs' common mode as
  a fraction of each condition's supply) and a statistic's estimate
  under its bound came from its every measurement; and no report gives a
  net's coupling to its own mirror image, the outputs' to each other,
  which the symmetry test, comparing each net's coupling with its
  image's, has no row for, so it came from summing the extracted
  netlist's capacitors by net. The layout that a port replaces was
  measured again by checking its files out, every report a cache hit.
  *Proposal:* a `describe` binary over `Drawn` and the dump, a report
  diff, and the coupling between mirror images in the symmetry report.
- **A change to `session.proto` reruns every simulation** (!191): the
  kernel's library depends on its Python proto (`sim/BUILD.bazel`), and
  one field cost about 28 CPU-hours. *Proposal:* narrow the kernel's
  dependencies, and pin them in a test.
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
  variant took a patched layout, 2 to 3 minutes. *Proposal:* a layout
  override per variant, or a target that extracts coupling only.
- **Spacing conflicts show only after a full draw** (!192): `expand`
  and explain lower nothing. One took 10 minutes to find.
  *Proposal:* check at `expand` the spacings that the contacts fix.
- **The edit tool runs only through Bazel** (!192), so it waits on
  Bazel's lock while tests run. *Proposal:* let `check` and `ruler`
  run without Bazel.
- **`lowering.py` is about 2,770 lines**, `_lower` about 1,140 of them
  (!188); a rebase conflicted in five places. *Proposal:* split the
  lowering into stages.

## Docs

- **Figures are kept by hand** (!189, !193). One figure, the 27.0 aF
  between the double tail's outputs' capacitances at its old gaps,
  stands in four files; the StrongARM's README is about 2,000 lines;
  the blocks' area table in ic/blocks/README.md went stale with !189
  until !194. Recomputing them took one author about 3 hours.
  *Proposal:* generate the qualification tables from the reports, and
  check the area table against the goldens.
- **The required reading is long** (!190, !191): concepts.md and
  decisions.md, which every change reads, and the layout, picture and
  routing guides that AGENTS.md sends a layout's author to, come to
  about 4,600 lines before an area's own file. An opinion; the count
  holds. *Proposal:* AGENTS.md names, for each kind of change, the one
  guide it needs besides concepts.md and decisions.md.
- **What a column over a precise pair costs isn't written down where an
  author would look** (!210). On sky130A an `m3` column of the least
  width centred on a contact covers the edges of the gates beside it,
  which a precise pair's 1 % of unrelated metal allows about once
  (decisions/blocks.md, "The resistor-load preamplifier's picture keeps
  every input's and output's column beside its quad, ..."), so its
  picture stood every input's and output's column beside the quad,
  1.53 µm wider. Its author found that by arithmetic, not from the docs.
  *Proposal:* pictures.md's `clear` says what a column over a row costs
  each PDK's precise groups.

## What works well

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
- The symmetry test's same drops found where a draft of the current DAC
  ran its reference current through a row's gates' feed, which put M0's
  gates 95 µV below M2's on sky130A, past the 65 µV limit, as no
  geometric check could (!206).

## Refuted

- *A drawn schematic can't declare a port that nothing connects:* a
  lone `[name]` label declares it.
- *The edits test cuts off its pinned summary:* it appends the whole
  summary; only unittest's own diff is cut.
- *A spec check draws the layout twice:* `LayoutGenerator` draws it
  once a process.
