# Proposal: what building blocks taught us about Ledare, and the work in flight

Status: a list, not one design. It collects what the agents who built
!188 to !193 reported about Ledare itself (gaps, footguns, error
messages, ergonomics, tooling and docs), each claim about the code
checked against `main`, and the work that those merge requests left in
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

An item that several raised bit more than once. Citations name files
and functions rather than lines, which move.

## In flight

- **!191: Monte Carlo dealt by device, checked by its 95 % bound.** The
  remedies for the three checks that the bound fails, and the
  confidence level, are decided (its decisions and the blocks'
  requirements record them); its re-simulation and the blocks' README
  figures are under way.
- **An electromigration check.** decisions/verification.md ("Deferred")
  says to propose it once wires have widths, which !188 added: the
  limits in each descriptor (GF180's design manual gives them; SKY130's
  need a source), each wire's current at the spec's operating point
  through a resistive network of the drawn metal, for blocks that
  switch average and RMS currents from a transient, and a test per
  block and PDK. The folded cascode's supplies are as wide as its
  parameter file's arithmetic says, and nothing checks it.
- **Gap 20, a collector of one side of a row's bundle**
  ([routing_pictures.md](routing_pictures.md)). The reason for it is
  the folded cascode's finger counts: its picture draws the parameter
  file's finger counts only, which `drawable` checks, where the rows
  engine drew any. The picture's size, 82 lines by 309 columns, isn't a
  reason (decisions/authored_routing.md, "A picture draws a symmetric
  layout whole").
- **Gap 21, a large picture's lowering time**
  ([routing_pictures.md](routing_pictures.md)), which holds the design;
  the rule-space cache is done (!190). What the authors met is under
  [Tooling](#tooling-and-iteration-time).
- **Gap 15, blocks beside blocks** (`Beside`, `PassiveStack`, `Access`,
  `Corridor`, `Route`; routing_pictures.md, "Composition (paper)"): a
  picture draws one stack of native rows, and doesn't route resistors'
  or capacitors' terminals.
- **The last blocks on the rows engine**, `current_dac`,
  `resistor_preamp` and `miller_ota`, then deleting the rows engine's
  routing (routing_pictures.md, "Next", step 9). The Miller OTA (stacks
  side by side, its compensation's resistor and capacitor) and the
  resistor-load preamplifier (its resistors) wait on gap 15; the
  current DAC doesn't.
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
2. **The lowering's time** (gap 21; [Tooling](#tooling-and-iteration-time)):
   minutes per draw of a large picture, which also drives the timeouts.
3. **Columns that move without a word under `auto`**
   ([Footguns](#footguns)): it can leave an asymmetric layout that only
   extraction catches.
4. **Tools to describe a layout and compare reports**
   ([Tooling](#tooling-and-iteration-time)): three authors each spent
   about 2 hours writing their own.
5. **A Monte Carlo check that measures nothing**
   ([Footguns](#footguns)): the CDAC's on gf180mcuD passes, and only
   its README says that it checks nothing.

## Functionality gaps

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
- **Coupling is coarse to control under `auto`** (!193). Derived gaps
  put metal at its least spacing. The levers are a gap stated
  `at_least(...)`, a shield, and `spacing(a, b, times=k)`: per pair of
  sets of nets, a whole multiple, on every metal from `m2` up
  (`pictures/statements.py`). Keeping the StrongARM's clock off its
  outputs on gf180mcuD took eight extraction runs, and its latch–pair
  gap stays `at_least(1200)`; each try was a patched layout, as gaps
  can't be swept (see [Tooling](#tooling-and-iteration-time)).
  *Proposal:* spacing per layer or per channel, or let the lowering
  weigh declared sensitive nets when it places what is free.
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

- **Columns that move without a word under `auto`** (!189, !193). A
  change of gaps moves the columns that no constraint fixes, and `draw`
  may complete an order that the picture leaves open the other way
  round (which of two shapes stands left). With `auto` gaps the
  StrongARM's clock columns moved from ±0.56 to ±1.12 µm on gf180mcuD
  and from ±0.63 to ±1.86 µm on sky130A (its README, "The rows'
  gaps"). Explain lowers nothing (`explain.py`), so it shows no free
  ranges; a golden shows that a drawing changed, not what moved, and
  only the framework tests' pins say that. !193 fixed one case, a point
  that is its own image, which nothing held on its axis. *Proposal:*
  explain lists the points that no constraint fixes, and the layout
  golden records the orders that `draw` completes, so that a changed
  golden says which order changed. The tools under
  [Tooling](#tooling-and-iteration-time) that describe a layout would
  show the rest.
- **A partial symmetry declaration lets `auto` move a matched pair off
  centre** (!189). Declaring only the mirror bank's middle pair let the
  widening trade 70 nm of height for an off-centre pair; only the
  matching test at another size caught it. *Proposal:* check that a
  matched group's rows are under a declaration over the whole array.
- **A Monte Carlo check can measure nothing and pass** (!191). GF180's
  models give its resistors and MIM capacitors no mismatch, so the
  CDAC's 3-sigma DNL and INL on gf180mcuD are 0 and pass; its README
  says so, and nothing fails it. *Proposal:* a Monte Carlo check fails
  when its samples don't spread.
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
  33.76. *Proposal:* say so in AGENTS.md, and have a sweep snapshot
  its sources or warn.
- **ngspice ignores an unknown instance parameter** (!191), and on a
  subcircuit without a warning (proposals/gradient.md records `delvto`
  so); the kernel reads ngspice's log only on failure
  (`sim/kernel.py`). The conformance test that !191 adds catches it
  for mismatch parameters only. *Proposal:* the netlister checks each
  instance parameter that it writes against the subcircuit's or the
  model's parameters.
- **A statistical test pinned tighter than its sampling error**
  (!191): `operating_point_test` holds a 100-sample sigma to about
  ±4 %, which such a sigma knows to about 7 %. !191 pins a value that
  its dealing makes deterministic instead. *Proposal:* derive such
  tolerances from n.
- **A long line name hides what is drawn left of the margin** (!190).
  The margin is the longest line name plus one (`picture.py`); what is
  drawn left of it on other lines is dropped silently (`_Grid.char`,
  `_words`), and a bracket there fails as "] without [" (`_bands`).
  *Proposal:* refuse a line drawn into the margin, naming it.
- **A failed lowering leaves the rows widened** (!189): neither `lower`
  nor `draw` restores them. Low impact, as no block goes on after the
  error. *Proposal:* restore the rows on failure.

## Error messages

- **A via on a native contact** fails as a contradiction of the native
  `m1` pin window's lower and upper x, without the pad's width against
  the window's (!188; about 10 minutes to diagnose). *Proposal:* name
  both widths.
- **A column rising from the `•` at a collector label's end** fails
  deep in the lowering ("is not an endpoint on m3; declare a Via for a
  layer change", !190). *Proposal:* `expand` refuses it at the cell.
- **A planning action that times out** says only that it exceeded its
  300 seconds (`tools/python/timeout.py`; the limit is
  `spec/simulation.bzl`'s, !192), not that the time went into drawing
  the layout. *Proposal:* report the phase that ran.
- **An axis point that the contacts contradict** fails as a raw
  conflict (`2 …spine.x = 0 um`) that doesn't name the contact that puts
  it off the axis (!193). *Proposal:* `expand` names the contact.
- **More than 26 named lines** fail an assertion that prints only the
  name (`assert k < 26 and len(name) >= 2, name`) in `relabelling`, the
  renaming tests' helper (`routing/renaming.py`, !192), and the folded
  cascode's picture was cut to fit. *Proposal:* lift the limit, or
  raise an error that names it.

## Usability and ergonomics

- **Nothing helps write a large picture** (!190, !192). The edit tool
  checks, rules, inserts, deletes, moves and swaps; two authors wrote
  generators of about 600 lines in scratch code for their pictures.
  *Proposal:* scaffold a picture's bands and header from the placed
  rows, and a command that mirrors a region.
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
- **A sweep can use another layout only through an undocumented flag**
  (!189): `-- --layout=module:function` overrides the arguments file,
  but sweeps.md says to edit the generator (pictures.md documents the
  flag for explain only). *Proposal:* document it in sweeps.md.
- **A sweep can't clear an optional field** (!188; `parameters.py`
  documents the limit); the power switch's sweep needed a sentinel that
  its layout treats as unset. *Proposal:* a variant's list of fields to
  clear.
- **`golden_update` takes no target pattern** (!193): it queries every
  golden under `//ic/...`. *Proposal:* accept a pattern.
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

- **Test timeouts under a shared machine's load** (all six). Small
  tests get 60 s, and simulation actions 300 s (`spec/simulation.bzl`):
  `resistor_preamp`'s post-layout sessions of 8 samples take about
  200 s and pass it when the machine is loaded. `.bazelrc` sets no
  `--local_test_jobs`, and AGENTS.md gives no advice. Golden and
  matching tests take the block's size since !190.
  *Proposal:* a default or load-aware `--local_test_jobs`, timeouts
  measured per block, and advice in AGENTS.md.
- **The lowering's time, and the draws that repeat it** (!189, !190,
  !192). Gap 21 in [routing_pictures.md](routing_pictures.md) holds the
  measurements and the design; what the authors met:
  `IntegerMetric.solve` breaks ties with a solve per variable, those
  that equalities fix among them; the clearance check compares every
  pair of shapes, without bucketing by layer (`lowering.py`); `draw`
  lowers the whole graph again for each pass of orders that it adds
  (`_completions`: two vias on one column), and places the rows again
  where their room doesn't fit (`_needs`), 40 lowerings for the folded
  cascode at `auto`, 10 at its gaps stated; and the golden and matching
  tests and the spec checks each draw the layout again in their own
  process, about 3 minutes each for the folded cascode.
- **Little describes a drawn layout, and nothing compares two runs'
  reports** (!189, !191, !193). The rows' gaps and places are in
  `Layout.describe()`, and a golden test's `--dump` writes each
  drawing's box and description, but nothing gives the lowering count
  or time (`Drawn` keeps neither). The symmetry report keeps only
  mismatches and a count for mirror pairs, so a passing pair's margin is
  lost, and there is no diff of spec reports. Three authors each spent
  about 2 hours on tools of their own. *Proposal:* the lowering's count
  and time kept on `Drawn`, a `describe` binary over them and the dump,
  mirror pairs' margins in the symmetry report, and a report diff.
- **A change to `session.proto` reruns every simulation** (!191): the
  kernel's library depends on its Python proto (`sim/BUILD.bazel`), and
  one field cost about 28 CPU-hours. *Proposal:* narrow the kernel's
  dependencies, and pin them in a test.
- **A sweep runs every test at every condition unless its file says
  otherwise** (!188): `Sweep.tests` selects tests, but no flag does,
  and no sweep narrows the conditions; six variants took 15 to 80
  minutes. *Proposal:* a `--tests` flag, conditions per sweep, and
  `tests` more prominent in sweeps.md.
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
- **`timeout` stops Bazel with SIGTERM** (!191), which crashed the
  Bazel server on a run of over an hour; AGENTS.md says only to use
  finite timeouts. *Proposal:* recommend `timeout -s INT`, and say how
  to resume a run.
- **`lowering.py` is about 2,650 lines**, `_lower` about 1,075 of them
  (!188); a rebase conflicted in five places. *Proposal:* split the
  lowering into stages.
- **A simulation's progress message names only its request's file**
  (`spec/simulation.bzl`, !191), so a profile can't say which block's
  simulations cost what. *Proposal:* name the pool in it.
- **`//:format` doesn't fix what `//:format.check` flags** (!188): the
  check runs buildifier's lint with every warning, the fix doesn't
  apply its lint fixes (`tools/format/BUILD.bazel`). *Proposal:* add
  `-lint=fix` to the fix's arguments.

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
- **The picture parser's pitfalls have no list** (!192): labels that
  touch, vias that touch and arrows at the edge each cost a cycle,
  though each error was clear. *Proposal:* a short list in pictures.md.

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

## Refuted

- *A drawn schematic can't declare a port that nothing connects:* a
  lone `[name]` label declares it.
- *The edits test cuts off its pinned summary:* it appends the whole
  summary; only unittest's own diff is cut.
- *A spec check draws the layout twice:* `LayoutGenerator` draws it
  once a process.
