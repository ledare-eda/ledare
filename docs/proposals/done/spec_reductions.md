<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a spec holds figures across its conditions

Status: done on 2026-12-09. Steps 1 to 7 are built and merged on main, and the
durable decisions are recorded in `docs/internal/decisions/` (specs.md, and
blocks.md of the mirror bank and the double tail). Step 0,
[the reading test](#the-reading-test), was not run before the words landed. Its
agent half was run on 2026-12-09 (its bullet below), and the lead decided that
day to close the proposal with its designer half deferred, which can still be
run. The words stand as they landed, those that
[open question 3](#open-questions) left open until the reading test had run
among them: `peak_to_peak`, `greatest` and `least`, `derived`, `over`, `per` and
`points`. A word that a reading test renames later is renamed as step 1 renamed
`every`, the old word simply gone, with no refusal of its own. Open questions 1
and 2 are deferred (decisions/specs.md, "Deferred"): a type that states a
simulation's temperature until a block needs it, as a trimmed reference or an RC
oscillator would, and a figure at a named point of an axis until a requirement
needs what an instance's `at = pvt(...)` doesn't give. The two problems of
[Down to the waveform](#down-to-the-waveform), exploring a circuit's simulations
and the size of the cache, remain proposals of their own to write. The sections
below keep the proposal's text as written before and during the work, its
citations of the code as they stood then.

- **Proposal** (#286, `8b2b5698b`).
- **A limit's bounds** (#289, `7134021a0`), no step but the fix that
  [A limit](#rules) names, "fixed apart from these steps and before step 3": the
  runner converts a limit's bounds in the test's scope, as the checker types
  them, so that a limit reads a measure's figure through a key or a position,
  which the runner had refused after every simulation had run.
- **Step 1, `every` becomes `worst`** (#338, `6d84b98de`): the reader's and the
  printer's word, the checker's, the runner's and the verification view's words,
  and 21 expectations of four blocks' specs, the double tail's 9, the
  StrongARM's 6, the CDAC's 4 and the current DAC's 2. The old word is simply
  gone, by the lead's decision of 2026-12-08 that a renamed word gets no refusal
  of its own, and the model's and the report's fields keep `every`. The reports
  kept their bytes, the views showed `worst` where they had shown `every`, and
  no simulation ran again.
- **Step 2, `points`** (#340, `e66ce1fbe`): an axis whose rows each set several
  columns, which a report records in `Condition.swept`, and whose column chooses
  no table of cases. The current DAC's `transition` became
  `points("transition", columns = ["before", "after"], ...)`; its reports record
  `before` and `after` where they recorded `transition`, and are otherwise as
  they were, of the same solver requests.
- **Step 3, `greatest`, `least` and `peak_to_peak` across a collection** (#346,
  `574ed029d`): beside `sum`, of its operands, recording the member or members
  that set the value, or the first that is no number
  (`Measurement.collection_reduction`). No block's spec used them when this step
  landed.
- **Step 4, `derived`** (#349, `21d628738`): a test's named values between its
  measures and its expectations, each of at most one reduction, evaluated when
  first read and never recorded. Every pass that walks what an expectation reads
  walks through them, and the verification view evaluates them through the
  runner's own evaluator.
- **Step 5, reductions over a test's conditions**, in three PRs that landed
  together:
  - *the format* (#352, `d7fe04b3c`): `over` and `per` on the three words, a
    formula of a list of axes' names, `supply` among the condition's own axes,
    and the groups' rules, which the runner holds where it plans, before any
    solve. It added the rule that an expectation's label is ASCII letters,
    digits, `_` and `-`, with `{}` only where `each(...)`'s key stands, as the
    view's selectors name a line by its label (the owner's decision of
    2026-12-09); all 145 labels of the repository's specs already held to it. It
    was rebased onto #377, no step of this proposal, by which a table may have
    cases that a test doesn't sweep its axis to, so its axes read a table's case
    only where a test's conditions reach it, as #377 holds what a case reads;
  - *the runner and the report* (#356, `55e5a3227`): a case a group, its
    measurement's `Measurement.group` and the records of the reductions that it
    reads, a label's measurements all of one kind, at conditions or at groups,
    and an `after_layout` subset that runs each group whole or not at all;
  - *the views* (#359, `e8fa9eb96`): a line of groups in the verification view,
    each group a place of its own; each row tied to its expectation, and of
    `each(...)` its member's key, and named by its label where no other row of
    its test shares it in either check, else by an id made of the expectations
    that it is of; and the words that say what a line reduces.
- **Step 6, a statistic of a reduction of each sample** (#387, `15b29505a`): a
  derived value's reduction over conditions of a population's figure is a value
  of each sample, which a statistic alone reads, the samples paired by their
  numbers; its record keeps the reduction's shape and no sample's value. The
  mirror bank's `drift` test holds each output's ratio's drift over temperature
  of each part by `max_ratio_drift_3sigma`, 0.85 % on gf180mcuD and 0.95 % on
  sky130A, a regression ceiling about a quarter above the largest bound
  measured, rounded outwards. Its calls are the matching test's: the pools'
  session requests were byte for byte those without it, and no solver ran.
- **Step 7, the double tail's kickback over the common mode** (#388,
  `3c70d3531`): `kick := greatest(cycles.cycles.kickback)` and its
  `peak_to_peak` over the common mode at each of the `decisions` test's 30
  corners, temperatures and supplies, held by
  `max_kickback_variation_per_smallest_input`, 0.015 of the smallest input (75
  µV) on gf180mcuD and 0.035 (175 µV) on sky130A, a quarter above the most
  measured before and after layout, 56.4 and 136.6 µV, rounded outwards. Every
  cycle's kickback was positive, the least 99.9 µV, so a run's greatest is its
  largest magnitude. It reads the test's calls, and no solver action ran again.
- **Step 0, the agent half** (2026-12-09, no PR): two agents, one Claude Opus
  and one GPT, that read the public docs alone took the reading test on the
  comparator's 24 points (the downstream README's table) and a 200 µV limit, and
  their answers were graded by running the checker and the runner on them.
  - **What they read alike.** Both wrote the check as
    `peak_to_peak(run.kickback, over = "input")` over a `points` axis and
    predicted its 280 µV, failing, set by code 101 at 0.625 and code 110 at
    0.75. Both predicted the refusal of an added supply axis, the same value
    with an end point removed, and a failed build at a failed solve. Both
    refused the spread within each gain code over `points` columns, and both
    wrote the statistic of each part's spread over temperature as a derived
    value that `3 * sigma(...)` reads. No word misread changed an answer, so the
    words stand.
  - **What both missed.** Their signed reading, `to(x * (a / b), "V")`, is
    refused: `V*(V/V)` is no `V`, while `x * a / b` checks. Both judged the
    spread within each gain code impossible as one check, but sweeping the code
    and a position within its range as a product holds it, as each code's
    positions are alike.
  - **Doc gaps** for a change of their own: what a failed call is beside a
    failed simulation, `sigma`'s estimator and bound (15.9 times the estimate at
    2 samples), the units of a product with a ratio, "none is the nominal
    condition", where a group's error is placed, the density of
    `Measurement.group`'s paragraph, and which of the checker and the plan
    refuses what.
  - **Language findings** for the lead: no word for a signed extreme, the member
    of largest magnitude with its sign; `max` of a collection refused without
    naming `greatest`; and whether the code-by-position sweep above is meant.

Proposed on 2026-12-07, with its [steps](#steps).

A downstream converter's comparator asked for it: its contract bounds the
kickback at every input, which its spec holds, and the kickback's
input-dependent part, the most less the least over the input range, which its
spec doesn't hold, so its README states that figure by hand. The request
proposed one word, `spread(value, over = "common_mode")`. This proposal answers
a class of requirement instead, so that another block's other reduction is an
entry of a table and not a word more. The class is this: **a declared set of a
test's points reduced to a figure, with a verdict that names the points that set
it.** [The survey](#survey) says what is outside it.

## What a spec can't hold

An expectation is evaluated at one condition. A spec handles many values in four
places, each in its own way:

| The values are | Written as | Handled by |
| -- | -- | -- |
| A collection in one result (cycles, codes, outputs) | a path across it | `each` and `every` (`worst` since step 1), which hold each member; `sum`, which adds them |
| Monte Carlo samples | `monte_carlo(...)` around the measure | `sigma`, `mean` |
| The cases of a gradient | `gradients(...)` around the measure | `threshold_sensitivity`, `current_factor_sensitivity` |
| The test's conditions | `conditions = ...` | nothing: each is held alone, the report keeps each, and the summary the worst |

So nothing reduces a figure over a test's conditions: that it varies by at most
so much over an input range, a temperature range or a supply range, or that its
extremes over a setting stand about a value. Temperature and the supply are axes
of the condition, which no measurement type sweeps, so these can't move into a
type either.

Two spellings exist today, for points that a bench states one by one. An
instance measured at a fixed condition, `at = pvt(...)`, gives a reference: the
low-offset OTA holds its `systematic_drift`, each condition's offset less its
nominal one's scaled with the supply, that way
([ota_low_offset.spec](../../../blocks/ota/ota_low_offset.spec)). And an
expectation reads several measures, so an instance at each point and
`max(...) - min(...)` of their figures is a spread:
`max(low.phase_margin, high.phase_margin) - min(low.phase_margin, high.phase_margin)`
was accepted by the checker in the Miller OTA's output swing test and recorded
at its 225 conditions (the author's trial on main `4a60c1b08`, not kept).
Neither reduces over the conditions that a test sweeps, and the second needs an
instance a point and a figure that is one value.

## The model

A figure is a table: one value at each point of the axes that it varies over. An
expectation holds its value at every point that is left once its reductions have
collapsed the axes that they name. The axes come from three places, and each
keeps the reductions that mean something of it:

| Axis | Comes from | Reduced by |
| -- | -- | -- |
| A result's collection | the type's result, crossed by a path | `sum`, and `greatest`, `least`, `peak_to_peak`; `each` and `worst` hold it, unreduced |
| Samples | `monte_carlo(...)` | `sigma`, `mean` |
| Gradient cases | `gradients(...)` | the two sensitivities |
| The conditions' axes: corner, passive corner, temperature, supply, the block's own | the test's `conditions` | `peak_to_peak`, `greatest`, `least`, with the axes named |

The table is closed, and what it leaves out is refused: a sum or a mean over
conditions, as corners are no population, and a range over samples, whose spread
is `sigma`'s to estimate. A new reduction is an entry of this table: it takes
the grammar and the record's shape of the others of its row. What needs an
algorithm, a fit, a spectrum or a crossing, stays a measurement type's figure.

A figure has a unit and the axes that it keeps, and the checker types both:

- **Its unit.** `greatest` and `least` give their argument's. `peak_to_peak`
  gives the greatest less the least, a difference in the unit in which an
  expectation's margin is one today: in K of degC, in dB of a level. Their
  argument is a quantity or a number, as `sum`'s is, never a bool. A member that
  is no number makes the result of each of the three no number, and its record
  names the first such member in the members' order; two ends of `peak_to_peak`
  that are one infinity do too, and its record names both. A value that is no
  number fails as one does today.
- **Its axes.** Those of its test's conditions that no reduction has collapsed,
  and its measure's samples where the measure is `monte_carlo(...)`'s. A
  reduction over conditions of such a figure is of each sample and keeps the
  samples, and what keeps samples is judged through `sigma` or `mean` alone, as
  such a measure is today. A reduction over conditions of a gradient's cases is
  refused.

One rule decides the defaults: **what is implicit may only make a check
stricter, and what can weaken it is written.** Holding a figure at every point
is strict. Combining points can hide one, so every reduction is a word in the
file, and a reduction over conditions writes both the axes that it collapses and
those that it keeps. What a test's conditions are is no default: they are part
of what a spec states, and a review reads them as it reads a limit.

## What a spec writes

Most expectations don't change:
`at_least(open_loop.dc_gain, min_dc_gain, label = "dc_gain")` reads as it does,
and its author needs none of what follows. Paths, slices, `each`, `sum`, the
statistics and the two wrappers stay as they are, and a path across a collection
still stands in one of the collection's words: that it holds several values is
written where it does. One word is renamed, and there are four additions.

**`every` becomes `worst`.** `each` and `every` both hold every member to the
limit and differ in what the report keeps, a row a member or one row of the
member nearest failing, which two words for "all" don't say. `worst` says it,
and says no direction, which the limit states, as the runner's message does,
"the worst of 8, at [3]":

```python
at_most(worst(cycles.cycles[1:].reset_high), 0.05 * condition().vdd, label = "reset_level")
within_relative(each(point.ratios), each(point.weights), r().max_ratio_error, label = "ratio_{}")
```

It is a spelling: the report's record, `Measurement.every`, keeps its name, and
a report's bytes are as they were but where an error's words name the word. A
functional check reads `is_true(worst(cycles.cycles.decided), ...)`. It changes
21 expectations of the blocks' specs, and the decision that named the word
([decisions/specs.md](../../internal/decisions/specs.md#expectations), "A test
holds several values to one limit by stating it of every one of them ...").

The additions:

1. **`greatest`, `least` and `peak_to_peak` across a collection.** Their operand
   is `sum`'s, an expression with one path across a collection:
   `greatest(abs(run.comparisons[1:].kickback))` is each run's largest kickback
   after the first comparison. The path shows the collection, so a result's axes
   need no names. They take what `sum` takes, a result's collection or the
   layout's coupling, a formula's dict by key beside it, and refuse what it
   refuses, an estimate of Monte Carlo samples and a collection of none. They
   stand where `sum` stands, an expectation's whole value, or a derived value's
   (below), and not inside `each` or `worst`, whose crossing they would take.
   `greatest` and `least` record the member that set them, as `worst` records
   the one nearest failing, and `peak_to_peak` both.

2. **`peak_to_peak`, `greatest` and `least` over the conditions' axes.** `over`
   names the axes that it collapses and `per` those that it keeps, and every
   axis of the conditions that its argument still varies over is in one of the
   two:
   `peak_to_peak(op.currents["VDD"], over = "temperature", per = ["corner", "supply"])`.
   The conditions that are alike in every axis of `per` form a group, and each
   group gives one value, so the line states its own shape: at each corner and
   supply, over the temperatures. `per` is left out where no axis is kept, which
   says that too: one value of the whole test. A test that later sweeps another
   axis makes the reduction an error until its author says which list the axis
   is in. The condition's own axes are `corner`, `passive_corner`, `temperature`
   and `supply`; the first three are names that an axis of the block's own can't
   take today, and `supply` joins them. A spec's formula may bind a list of
   axes' names, `kept = ["corner", "temperature"]`, a kind of formula that these
   two lists alone read, `per = kept`.

3. **Derived values**, `derived = [name := <expression>]` in a test, between its
   measures and its expectations, so that a test reads in order: where it runs,
   what it measures, what it derives of that and what it expects. An expression
   holds at most one reduction, as a statistic reads no statistic today, so a
   second reduction reads a value that the first one derived. A derived value is
   read by those below it and by the expectations, and isn't recorded for being
   bound. It is evaluated when it is first read, once a condition or a group, as
   a formula is, and one that nothing reads is refused, as a formula is.

4. **An axis whose points set several values at once**, `points(...)`. The
   comparator's stimulus is a gain code and an input together, which it writes
   today as 27 summed products of four sweeps. As one axis:

   ```python
   inputs = points(
       "input",
       columns = ["g2", "g1", "g0", "common_mode"],
       rows = [
           [q("0 1"), q("0 1"), q("0 1"), q("0 1")],
           [q("0 1"), q("0 1"), q("0 1"), q("0.0625 1")],
           ...
       ],
   )
   ```

   The bench still reads `condition()["common_mode"]` and `condition()["g2"]`;
   the spec names the axis, `input`. An axis's name is a sweep's or a table of
   points', never both in a spec. Every table of one axis's name has the same
   columns, each named once. A row has a value of each, written in place as a
   sweep's are, and a column's values are of one dimension and one kind, in
   every table, as a sweep's of one name are. A point is its row's values, and
   the tables share the points whose rows are equal. A column is read and is no
   axis: it stands in no `over` or `per`, and a product assigns a name once, so
   no sweep and no other table of points beside it has a column's name, as a
   test sweeps a name once today.

   What the other three need of it is only that the stimulus is one axis, which
   the format gives today: an index swept in `1` and a table of cases of each
   value, as the current DAC chooses its outputs' levels. That form scatters a
   point's four values over four tables and records the point as its index. The
   row form keeps them together, and a report records each column's value. Of
   the four, this is the convenience.

The comparator's tests, with the two spreads that its README holds by hand ("Its
input-dependent part under 0.5 LSB, of the kickback and of the threshold with
`inp` on the hold capacitor"). Its nominal condition's 24 inputs and its
corners' three are each a test of its own ([Rules](#rules)). `process` is its
spec's `corners() * temperatures(-20, 120)`, and `corner_inputs` the three rows
of `input` that it measures there:

```python
"kickback": test(
    conditions = inputs,
    measures = [run := bench().kicked],
    derived = [kick := greatest(abs(run.comparisons[1:].kickback))],
    expect = [
        within(worst(run.comparisons[1:].kickback), q("0 V"), r().max_kickback, label = "kickback"),
        within(worst(run.comparisons[1:].excursion), q("0 V"), r().max_excursion, label = "excursion"),
        within(run.offset, q("0 V"), r().max_kickback, label = "offset_on_hold"),
        within(run.input_drift, q("0 V"), r().max_drift, label = "drift"),
        at_most(peak_to_peak(kick, over = "input"), r().max_kickback_variation, label = "kickback_variation"),
        at_most(peak_to_peak(run.offset, over = "input"), r().max_kickback_variation, label = "offset_variation"),
    ],
),
"kickback_at_corners": test(
    conditions = process * corner_inputs,
    measures = [run := bench().kicked],
    derived = [kick := greatest(abs(run.comparisons[1:].kickback))],
    expect = [
        within(worst(run.comparisons[1:].kickback), q("0 V"), r().max_kickback, label = "kickback"),
        ...
        at_most(
            peak_to_peak(kick, over = "input", per = ["corner", "temperature"]),
            r().max_kickback_variation,
            label = "kickback_variation",
        ),
    ],
),
```

Only the kickback needs a derived value: it is eight comparisons a run, so two
reductions. The threshold on the hold capacitor, `run.offset`, is one value a
run, and its spread is written in place. The second test's ten groups, a corner
and a temperature each, are of three calls each; it shows the kickback's spread
alone, and whether the contract holds the threshold's at the corners too is its
owner's to say.

## Worked examples

Each example is computed from figures that exist, to show what each reading of a
requirement gives, what a missing point does and what an added axis does.

### The comparator's kickback

The downstream README's table gives the kickback at the decision and the
threshold on the hold capacitor at 24 inputs at the nominal condition, three
inputs of each of eight gain codes. Its spec's report wasn't on disk, so the
eight comparisons of each run weren't read: that the table's figure is each
run's largest magnitude is assumed, and whether the contract means the spread of
that magnitude or of the signed kickback is the contract owner's to say. The two
agree where every comparison of every run is positive, which the table can't
show.

Three groupings of "the most less the least over the input range", as arithmetic
on the table, against the limit of 402.85 µV:

| Grouping | Groups | Kickback | Threshold | By the rules below |
| -- | -- | -- | -- | -- |
| Over the input points, a gain code and an input together | 1 of 24 | 280 µV | 354 µV | accepted |
| Over the input, within each gain code (the request's `over = "common_mode"`) | 8 of 3 | 170 µV | 192 µV | refused: each code's three inputs are other inputs |
| Over the gain code, at each input | 7 of 2, 10 of 1 | 122 µV | 180 µV | refused: ten groups of one point, and the pairs of other codes |

The README states the first, 280 µV and 354 µV: of the kickback, 484 µV at code
110 at 0.75 of the supply to 764 µV at code 101 at 0.625. The request's own
wording gives the second, as the conditions that differ only in `common_mode`
are each gain code's three. As arithmetic all three figures are under the limit,
and **at a limit of 200 µV the first is over it and the other two are under**,
in both columns; as checks the other two are refused at any limit. A limit
between is the test that an author, a reader and the checker read one
requirement alike.

What the example decides:

- The stimulus is one axis. `peak_to_peak(kick, over = "input")` reads as the
  requirement does, and a later edit that splits the gain code out of `input`
  leaves `over = "input"` naming no axis, an error.
- Of four sweeps, `over = "common_mode"` alone is an error: the gain's three
  axes are in neither list. In `over` with it they give the first grouping. In
  `per` they give the request's, which is refused, as its groups cover unlike
  inputs; a spec that means a spread within each code states each code's three
  inputs as a test.
- The report names the two points that set the value, of the kickback code 110
  at 0.75 and code 101 at 0.625. A reviewer sees that they are of two gain
  codes, which a spread within a code can't be.

The corners' figures aren't in the README, so none is computed here.

### A spread over temperature

No block bounds a figure's spread over its temperatures, so the Miller OTA's
supply current stands in: its operating point's test measures it at 45
conditions on gf180mcuD, five corners, three temperatures and three supplies
(`//blocks/miller_ota:miller_ota_gf180mcuD_report` of main `4a60c1b08`, before
layout).

| `peak_to_peak(op.currents["VDD"], ...)` | Groups | Least | Greatest |
| -- | -- | -- | -- |
| `over = "temperature", per = ["corner", "supply"]` | 15 of 3 | 1.83 µA | 3.29 µA |
| `over = ["temperature", "supply"], per = "corner"` | 5 of 9 | 9.38 µA | 9.65 µA |
| `over = ["corner", "temperature", "supply"]` | 1 of 45 |  | 18.29 µA |

The three are different requirements, a drift at a fixed supply, a variation
over one part's operating range and a total over parts, and their greatest
values, 3.29, 9.65 and 18.29 µA, are 5.6 times apart from the first to the last.

**An added axis.** Had the test swept corners and temperatures alone, at the
nominal supply, `over = "temperature", per = "corner"` gives five groups and
2.71 µA. Adding `supplies(0.9, 1.0, 1.1)` to its conditions is then an error at
the reduction, which names the supply in neither list. In `per` it gives fifteen
groups and 3.29 µA, in `over` five and 9.65 µA: the two requirements, of which
the edit's author states one, in the spec's text, where a review reads it. With
`over` alone the first would be taken without a word, and an author who meant
the second would check 3.29 µA where the variation is 9.65 µA, with no change
near the expectation to read.

**A missing point.** The greatest drift is at ss at 0.9 of the supply: 502.767,
504.101 and 506.058 µA at -40, 27 and 125 degC, 3.291 µA. Were that group's
point at 125 degC dropped without a word, the other two give 1.334 µA, 41 % of
it. A point is missing in three ways, which a reduction keeps apart
([Rules](#rules)):

- *It gave no value.* An analysis that fails fails its solver's action today, so
  the build fails before any report; a call whose extraction is refused fails
  its condition, and a figure that its type left unset fails its expectation,
  both of which the report records. In each case no group passes on the points
  that are left.
- *The test doesn't plan it.* An edit that drops 125 degC from the test's
  conditions leaves every group whole and no value larger; here every one of the
  fifteen is smaller. That edit changes what the spec states, as an edit of a
  limit does, and is read as one.
- *Another group plans it.* Two groups of three points each, of unlike points,
  are two claims under one label.

### What keeps its meaning

Three expectations that cross a result's own axis, the first in its new
spelling, and what the model says each does:

- `at_most(worst(cycles.cycles[1:].reset_high), 0.05 * condition().vdd, ...)`,
  the double tail's: the figure varies over the cycles after the first and over
  the conditions; nothing is reduced; it is held at every cycle, the one nearest
  failing recorded with its members.
- `within_relative(each(point.ratios), each(point.weights), r().max_ratio_error, label = "ratio_{}")`,
  the mirror bank's: two figures of one measure's result over the same outputs,
  matched by their keys, held at each, each a row of its own.
- `at_most(each(3 * sigma(curves.linearity)), ...)`, the current DAC's: the
  samples are reduced, by the statistic, an estimate held by its bound, and the
  codes are held, each a row.

## What a report keeps

An expectation that reads a reduction over conditions records one measurement a
group, at the condition that its group shares, the collapsed axes absent, and
marked as a group's, so that no reader takes its condition for one of its
test's. It holds a record of each reduction over conditions that its value or a
bound reads, itself or through derived values, as two spreads that are added are
two, each with:

- the axes that it collapsed and those that it kept;
- the points that its conditions planned for the group, each by its values;
- every member's point and value, as `Every.members` keeps a collection's, and
  where the member's value is a collection's `greatest`, `least` or
  `peak_to_peak`, the key or the two that set it;
- the points of the least and of the greatest, of members that tie the first in
  the members' order;
- of a group that gives no value, the member's point and its error.

A member is named by its point on the axes of the reduction's argument. For each
earlier reduction that contributes to a member's value, the member identifies
the contributing group and the report keeps its record. Calls read directly
follow from their test, condition index, measure and sample. Calls read through
earlier reductions follow through their group records. An expression that reads
only condition fields needs no calls. Step 5 designs how the records nest.

Where its argument keeps samples, a reduction is of each sample, and its group
keeps one record of its shape, its kind, its derived value, the axes that it
collapsed and kept, and its group's values, marked as of each sample. A
statistic reads its values, and the statistic's measurement records what one
records today, its estimate, its count and its confidence, at its group's
condition, with the axes that were collapsed before it. A sample's value isn't
kept, as it isn't today, so the record omits the samples' values and its
members, and the points that set it, which may be other points of each sample.

A check's case is a test at a condition today, which runs the test's
expectations in their order. Those cases stay, by their names and in their
order, and run the expectations that read no reduction over conditions; a test
that has none of those has none of these cases. Each expectation whose value or
bound reads one, itself or through derived values, adds a case a group, of the
axes that its value and its bounds keep, named by its test, its label and the
group. It is evaluated there once, from every call that its plan names, in the
shard that the case is dealt to, and records what it records anywhere: one
measurement, of `each` one a key, by its key, and of `worst` one with its
members. In a shard's report a test's measurements of its groups follow those of
its conditions, and a merge of shards appends each shard's, as today.

The README's table of the kickback by input is then a rendering of the report.
The view and the checker say each such expectation back in words, with its
shape: "at each corner and supply (15 groups), the spread over 3 temperatures of
the supply current". A spec is its own judge, as a layout is not: nothing checks
that a spec checks what was meant, and its author may be an agent. The written
lists are the first check, where a review reads the spec; the tool's reading
back is the second, for whoever opens the report.

A report's condition records the nominal passive corner as an absent field
today. An axis that a reduction collapses or groups by needs each point's value
written, the nominal one too.

## Rules

- **Its axes.** The two lists of a reduction over conditions name, each once,
  every axis of the conditions that its argument still varies over: of a
  measure's figure, those of its test's conditions; of a derived value that a
  reduction gave, those of that reduction's `per`. An axis that the argument
  doesn't vary over is an error in either list. Of the condition's own axes, a
  test's conditions have each that any of their products states, a product that
  states none of one being at its nominal value. Of the block's own, they have
  each that every product sweeps, as an expression reads one today; a test in
  which only some products sweep one holds no reduction over conditions.

- **Its points.** A point of an axis is a value of it in the test's conditions
  as the runner resolves them, a supply above the PDK's cap at the cap. Two
  values that are equal in one unit are one point. A group has one member a
  point: the runner keeps a condition that is stated twice as two, but where its
  supply is at the cap, and a test whose resolved conditions hold one twice
  holds no reduction over conditions.

- **Its groups.** Every group covers the same points of the collapsed axes, by
  their values, not their count, and at least two. A spec that spreads over
  unlike sets, as the comparator's nominal condition and its corners, states
  each as a test of its own, with a verdict of its own. The rule adds no
  condition to a test: its conditions are as sparse as its author plans them,
  and the rule is of a reduction's groups alone.

- **Its plan.** A group is held to the points that its test's conditions plan,
  each of which gives its value: a call that fails, an extraction that is
  refused or a quantity that its type left unset prevents a pass, by failing the
  build or by the group's record of the error in place of a value.

- **Its argument.** It gives one value at each point of the axes that it still
  varies over, and the reduction takes those: of a measure's figure a value a
  condition, of the measures that it reads there, as an expectation's value is
  evaluated today; of a derived value that a reduction gave, a value a group,
  each read once. Where it reads a measure of samples it reads that measure
  alone, as a statistic's argument does today. A value that varies over no
  condition, the layout's size or a figure of a test without conditions, has no
  axis to name and so no reduction.

- **An expression's axes.** An expression is evaluated at each point of the axes
  that its operands vary over, an operand that varies over fewer being the same
  along the others, as `condition().vdd` is beside a figure today. A read of the
  condition varies over the axis that it reads where the test's conditions state
  that axis, and is one value where they don't: `condition().vdd` and
  `condition().supply_scale` over the supply, a formula over what it reads, a
  column over its table's axis. What a reduction has collapsed stays collapsed
  for whatever reads its result: no operand of an expression that reads it
  varies over an axis that it collapsed, however many derived values lie
  between. An expectation's value and its bounds are operands of one comparison
  in this, so that a bound may read a reduction's result as a value may, and the
  expectation is then held at the groups that the two keep. So an expression
  that reads a spread over the supply reads no `condition().vdd`, itself or
  through a formula, nor does a bound that it is held to, and it isn't set
  against a measure's figure, which still varies over the supply. An expectation
  of the same test that reads no reduction's result reads the condition as it
  does today. Inside the reduction each condition's own is read, as
  `peak_to_peak(op.currents["VDD"] / condition().vdd, ...)`.

- **One reduction an expression.** A statistic of samples is the last: what else
  is reduced is reduced of each sample first, in a derived value, which is then
  one value a sample and a kept group:

  ```python
  "offset_drift": test(
      conditions = corners() * temperatures(-40, 27, 125),
      measures = [offsets := monte_carlo(bench().offset, samples = 50)],
      derived = [drift := peak_to_peak(offsets.offset, over = "temperature", per = "corner")],
      expect = [at_most(3 * sigma(drift), r().max_offset_drift_3sigma, label = "offset_drift_3sigma")],
  ),
  ```

  It is the spread of each part's own drift, at each corner, an estimate that is
  held by its bound as every statistic is; nothing reduces an estimate. A sample
  is one part at every condition: "Sample k has seed k", and each device's
  mismatch is dealt from k and the device's identity
  ([simulations.md](../../simulations.md#populations)).

- **Selection.** A collection keeps today's positions, slices and keys. The
  conditions have none: a subset of them is the test's `conditions`. Nothing
  selects by a figure's value.

- **Two collections.** Arithmetic between two paths across collections stays
  refused, as `each(curve.outp - curve.outn)` is today.

- **A limit.** A limit's bound reads what a value reads but a statistic of
  samples or of a gradient's cases, itself or in a derived value that it reads:
  a measure's figure by its fields, its keys and its positions, and a derived
  value that holds none. That is the rule proposed. Today the runner reads a
  limit otherwise than the checker types it: the checker accepts a figure
  through a key or a position, and the runner refuses it after its simulations,
  a bug that is fixed apart from these steps and before step 3, with what else
  the two disagree on of a limit.

- **Where a rule refuses.** What a rule here refuses of a spec's text or of its
  plan, its words, its units, its axes and its groups' points, the checker
  refuses, or the runner where it plans, before any solve, and a test of each
  such rule holds the two to agree. What depends on a result, a collection of
  none, a quantity left unset or a value that is no number, is found where the
  report is written, and prevents a pass.

## Survey

### The blocks' specs

Every expectation of the 19 specs under `blocks/`, by its value's form:

| Value | Count |
| -- | -- |
| A figure of a measure, or arithmetic of them | 119 |
| The layout's size | 23 |
| `every` (`worst` since step 1) across a collection, 2 of a statistic | 21 |
| `each` across a collection: 2 of a statistic, 4 of a gradient sensitivity, 1 with a limit of each key's own | 18 |
| `each` of a dict written in the file | 12 |
| `sum` across the layout's coupling | 3 |
| `sigma` or `mean` of samples | 21 |
| A gradient sensitivity | 12 |
| Total | 229 |

All 229 keep their meaning and their records; the 21 of `every` change that
word. None reduces over conditions. So this corpus shows that the surface is
kept, not that the additions suffice. The blocks' READMEs report figures across
conditions, as the Miller OTA's offset of a sizing experiment, "-0.70 to -1.73
mV over the conditions", and the OTA's noise's sensitivity to its band, "across
PVT"; a limit on a figure's spread across conditions that a README holds in a
spec's place wasn't looked for in each, and none was met. Nine of the twelve
dicts name bench instances at fixed points of what is an axis, the ends of an
output's range (`low`, `high`) or a step's direction (`up`, `down`); `points`
could state those, and needn't. Five specs sweep an axis of the block's own, and
one formula of conditions is a sum, the mirror bank's `matching`, whose test
holds each condition alone and stays as it is; a reduction over its temperatures
would have groups of three points and of one, and be refused.

### Requirements of blocks that aren't built

From the author's knowledge of datasheets, not from a block or a source that was
read for it: a reference, a regulator, an oscillator and an amplifier beyond the
OTAs, by how a spec would hold each.

| Class | Examples | Held by |
| -- | -- | -- |
| A value at every condition | accuracy over line, load and temperature; quiescent current | today's expectations |
| A statistic of samples | initial accuracy, offset | today's |
| A figure of one simulation | PSRR, noise, dropout, load transient, start-up | a measurement type |
| A difference from a reference point | drift from 27 degC, load regulation between two loads | an instance at the reference, today, as the low-offset OTA's `systematic_drift` |
| A slope, a fit, a crossing or an order along a stimulus | a tuning curve that rises with each code, the level at which a gain has fallen 1 dB | a type that sweeps or searches the stimulus, today: a type drives its fixture's sources and searches over stages |
| One setting that meets several limits together | a trim code that gives the frequency and the current | a search type that finds the setting and gives the figures at it, today, where the setting is the block's input |
| A spread over an axis | a reference's box-method drift, line regulation, gain flatness over common mode | `peak_to_peak`, of the points that its test states, which is the box's where they hold its extremes; a limit that is normalized is stated of a reference and a span that the spec states, as it reads no collapsed axis |
| The extremes of an axis stand about a value | a tuned frequency's least below a band and its greatest above it | `greatest` and `least`; that they bracket the band, not that a setting reaches each frequency in it |
| A statistic of a figure across conditions | offset drift per part, a reference's drift over mismatch | a reduction of each sample, then the statistic |
| A slope, a fit, a crossing or an order along the temperature | the worst local slope, a curvature, a thermal trip point | a gap: a type's plan takes no condition ([Open questions](#open-questions)) |
| A setting found at one condition, used at the others | a trim at 27 degC measured over temperature | the same gap: a search that trims at one temperature and measures at another |
| The share of parts that pass at every condition | a yield over the operating range | not a spec's: a query of each sample's results, which a report doesn't keep |
| An analysis that Ledare's interface lacks, which has `Op`, `Dc`, `Ac`, `Tran` and `Noise` | an oscillator's phase noise | not the format's |

The first six are held today, the next three by the additions. Of these
examples, what is left within a spec's reach is one family, an order or a
dependency along the temperature, which a reduction doesn't answer and a type
could, were it to state a simulation's temperature. The examples are the
author's, so they don't show that it is the only one: a setting found at one
point of any axis that a type doesn't drive, and used at the others, is of its
kind.

## Down to the waveform

Two other problems of Ledare's meet this one. Each is a proposal of its own to
write; this section states them and what they ask of this design, so that it
leaves room for both.

**Exploring a circuit.** A waveform is looked at today in the verification
view's saved vectors, within its budget, or by reading a pool's intermediate
outputs, which are laid out for the runner and not for a reader: a plot is an
Arrow file, an analysis's `<seed>_<index>.arrow`, with `m<position>_` before it
of a member of a session of several, or an operating point's or a noise's beside
it, in a directory named by its session's request's digest, and which measure
and condition it is of is in the pool's binary requests. A question of them is a
Python script on `data_run`, as the blocks' bench tests are
([decisions/specs.md](../../internal/decisions/specs.md#the-runner), "A block's
test or script that measures beyond its spec ..."). Nothing takes "this
instance, at these conditions, these nets" and gives something to query.

**The cache's size.** A plot is a float64 column a real vector and two a complex
one, uncompressed, and every plot of every session is an output of its solver's
action, so a cache holds it for as long as its collection lets it. On the
machine that this was written on, `du -sh` of the disk cache gave 257G on
2026-12-07, over the 250G of its `--experimental_disk_cache_gc_max_size`; its
`--experimental_disk_cache_gc_max_age` is 7d. That is the whole cache: how much
of it is plots wasn't measured, so it is no estimate of what a change would
save. The direction is that a solver's action reduces what it writes to what its
measurement asks, so that the waveform is no output at all, which today would
remove what exploring reads.

### The same shape at three levels

An analysis's sweep, its time, frequency or DC source, is an axis as a
condition's are, and a measurement type most often reduces along it:

| Level | Holds | Computed from the level above by | Today |
| -- | -- | -- | -- |
| Waveforms | the points of a plot | nothing | Arrow files, a plot each |
| Results | a call's figures: a measure at a condition, of one sample | its measurement type | each type's result message, in a pool's `extracted.binpb` |
| Measurements | a group's value, today a condition's | the spec's reductions | the report |

A type computes its figures from what its simulations saved: it may read one
operating point, combine several plots or a search's stages, and interpolate
between a solver's points. That needs an algorithm, so it is a program, where
the spec's reductions are a closed list. What neither states is a query's.

The levels are alike in shape and aren't one table of one key. A session is a
solver's action's result, keyed by its request, which serves each pool, block
and branch that asks for it where path mapping is set and the cache still holds
it. A call is a measure at a condition; it may plan several simulations, over a
search's stages, several calls may read one session, and an instance's
`at = pvt(...)` simulates at another condition than its test's. A group can cite
zero or more calls. A call that failed has a status and perhaps no plot. So what
joins the levels is links that are written, a verdict to its calls and a call to
the plots that it read and the condition that they were simulated at; and what
was simulated, a block, its netlist and a sweep's variant's parameters, is the
call's to name, as a session is shared.

### What this design takes from it

1. **A verdict is traced.** A measurement names its members' points where
   [the report keeps them](#what-a-report-keeps). Direct calls follow from their
   test, condition index, measure and sample. Calls read through earlier
   reductions follow through their group records. An expression that reads only
   condition fields needs no calls. A table for exploring links each call to the
   plots it read and gives the condition at which it was simulated. A sweep's
   variants are then axes of a question as a condition's are: the widths that
   meet a phase margin, ordered by their current, is a question of a sweep's
   results.
2. **Every planned call has a status**, as a reduction's group is held to its
   plan above. A table from which a failed call's row is left out gives the
   1.334 µA.
3. **A spec holds a type's named figure and never a waveform**, which holds
   today and stays. It is what would let a check's waveforms stop being outputs,
   and it keeps a measurement out of the spec's text. What else reads a pool's
   plots today, each of which needs its answer before they go: a search's
   advances, each call's extraction, a spec view's show calls and its saved
   curves, the bench view, and sign-off's readings of an activity's period.
4. **A call's sweep is its own.** A solver steps a transient as it must, so two
   calls' waveforms needn't share a point, and they meet only through an
   interpolation that is stated. Nothing in a spec pairs two calls' waveforms
   point by point, which the rules above refuse of any two collections.
5. **A figure is computed from what the solver saved.** An interpolation between
   its points is the type's own, stated in its program. A curve that is thinned
   to be drawn is drawn and never measured.

### For the two proposals

What follows are candidates, each to be tried on one exploration from end to end
before it constrains anything.

*Exploring.* A file in the bench's and the spec's language that states what a
test states without its expectations, and a tool that makes Arrow tables of it:
the calls with their status, each measure's results, and waveforms. SQL asks of
the results and the measurements, choosing, grouping and comparing calls,
conditions and a sweep's variants; the share of parts that pass at every
condition is such a question, of each sample's results. A waveform's crossing or
settling is no query: it wants a calculator, whose function of a family of
waveforms, one figure a call, is what a measurement type is. A raw waveform
could be a result, of a library type that returns its analysis's vectors, if a
raw vector can't then enter an ordinary spec. Ledare's plots are Arrow IPC files
already, a float64 column a vector, a complex vector's two parts, the names and
kinds in the metadata
([simulations.md](../../simulations.md#what-every-simulation-keeps-of-its-operating-point)),
which is Feather's format, so that an existing viewer may open one
([Elsewhere](#elsewhere); not tried). It could run as Bazel targets of a scratch
package, as a sweep's do ([sweeps.md](../../sweeps.md)), its solver's actions
that write raw plots tagged `no-cache` so that the cache doesn't keep them (a
tag of Bazel's
[common attributes](https://bazel.build/reference/be/common-definitions#common-attributes);
not tried), or outside Bazel, in process, as `data_run` does.

*Reduced solver outputs.* A solver's action depends on its request, its models
and its solve program alone, "not on bench, spec, measurement type or waveform
analysis code", and path mapping keys it by its request
([simulations.md](../../simulations.md#bazel-ownership-and-caching)). A
reduction inside it is either data in the request, of a closed list that the
kernel runs, or the type's program run in the action. The risks to weigh before
either:

- A completed solver's action is reused where its request, its models and its
  solve program are the same. Today a change of what a type computes from the
  vectors that it saved leaves its requests as they were, so no solve runs
  again, whatever else does; a change of what it saves, or of what a search's
  advance plans, makes other requests. With the reduction in the request, the
  first makes other requests too.
- The kernel is an input of each solver's action that runs it. A list of
  reductions that grows changes the kernel, and with it the key of every action
  that runs it, whatever its request.
- The gain isn't known. What to measure first, on existing types and a staged
  search among them: the bytes that plots keep, how often a session is reused,
  and how often a type extracts again from a session that it has.

## The reading test

Step 0: a test of reading and of writing, on a designer and on an agent that has
read only the public docs, each given the comparator's table of 24 points and
one requirement, that the kickback's spread over the input range is at most 200
µV:

- write the check, predict its verdict, and name the two points that set it;
- then say what changes when a supply is added, when a planned end point is
  removed, when a solve fails, and when two groups have as many points of unlike
  values;
- for the statistic, two parts whose worst temperatures differ, the value of
  each part worked by hand;
- a kickback of both signs, where its magnitude's spread and its own differ.

A wrong answer says whether the requirement or the language was misread. And the
comparator's owner confirms what the README's one kickback a run is.

## Where the code stands

Read at main `4a60c1b08`; the paths are under `ledare/spec/` where they name no
other place.

- **The words.** `each`, `every` and `sum` are a bool each of the model's
  `Expectation` (`format/format.proto`), read by `Reader::expectation`
  (`format/read.rs`), checked by `Checker::test`, `crossed_value` and
  `condition` (`format/check.rs`) and `Structure::each` (`format/structure.rs`),
  and printed by `expectation` (`format/print.rs`). A word is an arm in each,
  not an entry of a table. A refusal of an earlier form is an arm of the reader
  too: `RENAMED` (`format/names.rs`) holds the names of scopes alone.
- **A test.** `Test` has conditions, measures and expectations, its keywords
  `TEST`'s in `Reader::tests`. A measure's name is found through `Scope::Test`
  in `Checker::resolve`, and at the run by `Reading::name`
  (`runner/evaluation.rs`).
- **Conditions.** An `Axis` is of one of six kinds. `swept_once`
  (`format/check.rs`) finds the axes of the block's own that every product
  sweeps, and `Choice` types a read by its axis's name, once for each
  combination of the units that the axes are swept in. The runner's `resolve`
  (`runner/conditions.rs`) gives a test's conditions in order, lowers a supply
  to the PDK's cap and makes one of equal conditions whose supply is at the cap,
  and of no others: elsewhere a condition stated twice is two.
- **An evaluation.** `Evaluation::test` evaluates one test at one condition's
  index, through a `Reading` whose every read of a call's result is by an id of
  that index, the measure and the sample or case: `name`, `condition`,
  `crossing_figures`, `statistic`. It holds every call's extraction of the pool
  all the same (`Extracted`, `runner/figures.rs`).
- **Cases.** A check's case is a test at a condition's index (`case_name`),
  dealt to a shard by `Shard::dealt` (`runner/report.rs`). Every shard's action
  reads the pool's one `extracted.binpb` (`report.bzl`), so a shard holds every
  member of a group.
- **A measurement.** `Made::record` (`recording.rs`) writes it and
  `Evaluation::test` its condition, `Condition::recorded`: the corner, the
  temperature and the supply always, the block's own axes' values by their
  names, the sample where it isn't 0, and the passive corner empty where it is
  `tt`.
- **Its readers.** Summaries and merges are by test and label (`summaries.rs`,
  `merges.rs`). What reads a condition, each in its way: the verification view
  joins each measurement to one of its test's conditions by its whole identity,
  fails its action on one that matches none (`unjoined`,
  `ledare/view/spec/results.rs`), indexes a line's cells by the test's
  conditions and finds its worst by the summary's;
  `framework_tests/private/spec_view_blocks_test.py` requires one match by
  corner, passive corner, temperature and supply; and `describe_condition`
  (`words.rs`) requires a temperature and a supply, for the words of a failure
  or an error that the datasheet (`datasheet.py`), the sign-off table
  (`ledare/signoff/table/spec_held.rs`) and the Python's reading (`reading.py`)
  show. The datasheet words a summary's evaluations as conditions, and the
  sweep's table its worst as "over the spec's conditions"
  (`ledare/sweep/render.rs`).
- **Calls.** The runner makes a call for each test, condition, measure and
  sample, and merges none: two tests that measure one instance at one condition
  are two calls and two extractions. The ngspice compile program keys a member
  by its set of models and its lowered request's digest (`deck::request_digest`,
  `ledare/toolbox/ngspice/compile/`) before it makes sessions of the members,
  and a session's action is reused by its request. So whether two tests' calls
  solve once is their sessions' actions' to show, which wasn't run.

## Steps

Each step lands by itself, leaves every test passing and the bytes of every
report that records no error as they were where it doesn't say otherwise, and
revises the decisions that it changes
([below](#what-it-changes-of-the-decisions)). Steps 0, 1 and 2 start together,
as none waits for another; 3 to 6 follow in their order; 7 needs 5. What holds
the format is `//ledare/spec/format:format_test` and `format_slow_test`, whose
models made at random must hold each new field, and the blocks'
`//framework_tests/private/spec_format:<block>_format_test`; what holds the
runner and its reports is `//ledare/spec/runner:runner_test`.

0. **[The reading test](#the-reading-test).** No code. What it finds may rename
   a word of steps 3 to 5 before it lands; a word of step 1 or 2 that it renames
   after is renamed again, the old word simply gone.

1. **`every` becomes `worst`.** The reader's word, the old one simply gone (the
   lead decided on 2026-12-08 that a renamed word gets no refusal of its own);
   the printer's; the word in the messages of the format's checker (`check.rs`,
   `structure.rs`, `schema.rs`, `names.rs`) and of the runner where they are of
   a spec's text (`runner/evaluation.rs`, `runner/scope.rs`); and in the
   verification view, which writes an expectation's value as text (`fill.rs`)
   and reads the word back off it (`results_html.rs`). `several.rs` and
   `recording.rs` are the core's, whose words the Python's checks give too, so
   theirs are weighed apart. The comments that describe the written word follow,
   in `format.proto`, `measurement.proto`, the view's `bench_view.proto` and the
   measurements' `figure.proto` and `figure.py`. The model's field
   `Expectation.every`, the report's `Measurement.every` and the view's fields
   keep their names. 21 expectations of four specs, the double tail's 9, the
   StrongARM's 6, the CDAC's 4 and the current DAC's 2; their format tests; the
   tests and fixtures of the format, the runner and the view that write the
   word, `framework_tests/private/bench_view_blocks_test.py` among them;
   `docs/bench_format.md`, `writing_a_block.md` and `measurement_types.md`; the
   two blocks' READMEs that write it. Proposals that are done keep their words.
   A report whose error names the word changes that text. No simulation runs
   again, as no request changes.

2. **`points`.** A kind of `Axis` and its message; `AXES`; the reader's `axis`,
   beside `sweep`; the printer's; `Walk::axes` (`walk.rs`), which visits a row's
   values, and `structure.rs`; in the checker `sweeps`, `swept_once`,
   `swept_values`, `Checker::axis`, whose match of the kinds is whole, and
   `Choice`, which types a column as it types an axis; its own checks, a row's
   values against its columns, a column's units, and a name that a product
   assigns twice; whether a column may choose a table of cases; and the models
   made at random (`print_tests.rs`). In the runner `values` and `Assigned`
   (`runner/conditions.rs`), a point assigning each of its columns. What reads a
   resolved value by its name needs nothing (`runner/scope.rs`), nor what
   expands a formula of conditions (`formulas.rs`, `runner/hooks_spec.rs`); the
   view's `fill.rs` writes an axis by its kind. A report needs nothing new: a
   point records each column in `Condition.swept`. Its block is the current DAC,
   whose `transition` chooses a code before and one after by two tables of
   cases: `before` and `after` are `int32` parameters of its CodeTransition,
   bound to those tables' numbers today. The checker takes an expression in `1`
   for an integer parameter and the runner holds its value whole and in its
   range, so a column's read binds by the same path, which the step shows before
   the block changes. That block's reports then record `before` and `after`
   where they record `transition`, and its bench tests and its characterization,
   which pick a call by the axis (`current_dac_bench_test.py`,
   `characterize.py`), follow, with `docs/bench_format.md`, which describes the
   block's tables, and a section of it for `points`. If the read doesn't bind,
   framework tests hold the step alone. Its `output_case` stays tables: its
   levels are formulas, and a point's values are written in place.

3. **`greatest`, `least` and `peak_to_peak` across a collection.** In the model
   beside `sum`, of `sum`'s operands; the reader's, the checker's and the
   printer's arms beside `sum`'s, `peak_to_peak` typed by
   `quantity::difference_unit`, as `within`'s tolerance is; in the runner beside
   `Reading::sum` (`runner/evaluation.rs`), from `crossing_figures`; and a
   record of the member or members that set the value, a message of
   `Measurement` that step 5 shares, in the collection's members' order, which
   the step states. No block's spec uses it yet.

4. **`derived`.** A list of `Test`, each entry a name, its place and its
   expression; `TEST`'s keywords and `Reader::tests`, by `labelled`, as measures
   are read; the printer's `test`; `walk.rs`; `structure.rs`, its names apart
   from the formulas' and the measures'; in the checker `Scope::Test`,
   `formula_index`, `resolve` and `Checker::test`, which types each in its order
   and holds one reduction an expression; in the runner `Reading::name` and
   `Evaluation::test`, a derived value evaluated when it is first read. What
   walks a test's expectations for what they read reads through a derived value:
   `plan::needs_layout` and `runner_extension.rs`, by which a test that reads
   the layout's size waits for the layout, and the view's links from an
   expectation to its measures (`fill.rs`, `curves.rs`).

5. **Reductions over conditions**, in three parts.

   - *The format.* `over` and `per` on the three words, and a formula of a list
     of axes' names; the axes' names, `supply` joining the names that an axis of
     the block's own can't take (`CONDITION_OWN`); the two lists against the
     axes that the argument varies over; the axes of a derived value, of an
     expression's operands and of a limit. A measure of samples under a
     reduction over conditions is refused until step 6. The groups' rules need
     the resolved conditions, the PDK's cap among them, so the runner holds them
     where it plans, before any solve.
   - *The runner and the report.* An expectation whose value or bound reads a
     reduction over conditions is a case a group, beside its test's cases of a
     condition, which keep their names and their order and run the other
     expectations where the test has any (`case_name`, `Shard::dealt` and
     `report`'s loop, `runner/report.rs`). It evaluates the comparison from the
     planned inputs for that group, using condition indexes for reads of calls
     and group points for reads of earlier reductions. It states the order of a
     group's members, by which a tie and a value that is no number are named.
     `Measurement` gains what [a report keeps](#what-a-report-keeps), and its
     condition lacks the collapsed axes, a temperature or a supply among them,
     which `describe_condition` and what shows its words must then take: the
     datasheet, the sign-off table and the Python's reading. A group's
     measurement and its error record the expectation that they are of, by its
     position among its test's, and of `each({...})` its member's key, as a
     label is no expectation's identity: two expectations may share one.
     Summaries and merges keep summarizing by test and label, but refuse a label
     whose measurements are of two kinds, at the test's conditions and at groups
     of them, which only a run can find of an `each(...)` over keys that its
     measurements alone know: its test's error, with its label, once however its
     shards came, and no summary, as a label of two units is refused. The
     datasheet's and the sweep's words of a summary's evaluations, which are
     groups there, change too.
   - *The views.* The verification view tells a group's measurement by its mark
     before it joins a condition, and gives it a place of its own: a line's
     cells are indexed by its test's conditions and its worst found by a
     condition today (`results.rs`, `bench_view.proto`, `js/model.mjs`), so a
     group needs its identity, its worst, and links to the conditions of any
     calls its members read, directly or through earlier reductions.
     `spec_view_blocks_test.py` takes it too. The report's text and the view say
     each reduction back in words.

6. **A statistic of a reduction of each sample.** `Reading::statistic` reads the
   samples of one condition's index; it reads a derived value of each sample
   across its group's, the samples paired by their numbers. Its block is the
   mirror bank: its `matching` samples tt at three temperatures already, and a
   test of those conditions alone holds each output's ratio's drift, of each
   part. A derived value keeps no collection, so the test derives one an output
   by its key,
   `drift_outa := peak_to_peak(points.normalized_ratios["outa"], over = "temperature", per = "corner")`,
   and holds `each` of a dict of their statistics, as the fully differential
   OTA's spec holds its outputs', one case of its one group, a measurement a
   key. Its requirement is of its own, whose value the step chooses as step 7
   chooses its own. Its calls are `matching`'s again, which solve once where
   their sessions' requests are the same ([above](#where-the-code-stands)): the
   step confirms it by the solver's actions that run, and where they simulate
   again, or the requirement doesn't help it, framework tests hold the step
   alone.

7. **The double tail holds its kickback's dependence on the common mode.** Its
   `decisions` test sweeps the common mode at two values over 30 conditions of
   corner, temperature and supply, and holds each cycle's kickback:

   ```python
   derived = [kick := greatest(cycles.cycles.kickback)],
   ...
   at_most(
       peak_to_peak(kick, over = "common_mode", per = ["corner", "temperature", "supply"]),
       r().max_kickback_variation_per_smallest_input * r().smallest_input,
       label = "kickback_variation",
   ),
   ```

   Every cycle's kickback is positive at every condition, on both PDKs. From the
   reports of main `4a60c1b08`, before layout, each run's greatest kickback is
   104.0 to 191.1 µV on gf180mcuD and 131.6 to 414.0 µV on sky130A, against 1
   mV, and the spread over the common mode, of 30 groups of two, 26.0 to 56.4 µV
   and 2.2 to 110.8 µV, the greatest of each at ss, -40 degC and the highest
   supply on gf180mcuD and the lowest on sky130A. The requirement is a field
   more of `DoubleTailRequirements`, a fraction of the smallest input as its
   `max_kickback_per_smallest_input` is, which both PDKs' files set. The step
   chooses its value, above what the block measures before and after layout,
   with its reason in the files' comments, as the other requirements have
   theirs; the figures after layout weren't computed here. The spec is two
   blocks', `double_tail` and `double_tail_procedural`. Its format test pins
   places in the spec that the new lines move, and its README and its
   qualification's record state the kickback by hand. It reads the calls that
   the test makes, so no simulation is added.

The lead decided three things of the steps on 2026-12-07. The double tail's
limit is its step's to choose (7). The mirror bank gets its requirement where it
helps the step and adds little simulation (6). And the current DAC's reports may
change for `points` (2).

## What it changes of the decisions

In [decisions/specs.md](../../internal/decisions/specs.md), each by its first
words, with the step that revises it:

- "A test holds several values to one limit by stating it of every one of them
  (`every`), ...", "An expectation's value of several figures is `each(...)`,
  ..." and "A functional check, once the Python's `expect_true`, is ...": the
  word (1), and the collection's three more reductions (3).
- "A spec's formula may bind a dict by key, ...": the three reductions read one
  as `sum` does (3).
- "The format grows by additions, each a field or a word that a port adds when
  it needs it, ...": a word that is renamed (1), the reductions a closed table
  (3), and a formula of a list of axes' names (5).
- "An axis of the block's own is `sweep("iin", q("5e-6 A"), q("20e-6 A"))` among
  a product of conditions, ..." and "A table of cases chosen by an axis of the
  block's own is a formula, ...": an axis of points, and the current DAC's
  `transition`, which is the second's example (2).
- "A test's conditions, and a formula's of conditions, are a sum of products of
  axes, ...": what a reduction's groups ask of one (5).
- "A statistic reads one figure of its population, ...": or a derived value that
  keeps the samples (6).
- "Specs record expectations at declared conditions.": or of a group of them
  (5).
- "A report's condition records its temperature, its supply and the block's own
  dimensions ...": a group's records the axes that it keeps (5).
- "The runner writes each shard's report of a spec check as the Python check
  wrote it, ...", whose cases are dealt among its shards: a group is a case (5).
- "A spec check's results are shown by `<block>_<pdk>_verification_view`, ..."
  and "A line's figures are its type's (`show`) and its calls' saved curves,
  within a budget, ...": the word that a line's value is written in (1), and a
  group's place in the view (5).

## Open questions

1. **A type that states a simulation's temperature.** It is what the survey's
   gap needs: a thermal trip point is then a search over the temperature, a
   curvature a type that plans several temperatures and fits them, and a trim a
   search that finds its setting at 27 degC and measures at its call's own
   condition with the setting held, of the call's own corner and sample; a
   supply is a source of the fixture, which a type's `drives` may set already
   (not tried). It revises what the docs state of a type, "`plan` takes no
   condition: what varies by condition enters through the fixture's sources or
   the instance's parameters"
   ([measurement_types.md](../../measurement_types.md#a-type)), so it is a
   decision of its own, to take when a block needs it: a trimmed reference or an
   RC oscillator, as the next block to build downstream, would ask for it and
   for the reductions above together. What the deck's compiler shows of it
   (`ledare/toolbox/ngspice/compile/deck.rs`): the ngspice deck that it writes
   states its temperature once, a `.temp` line of its simulation's, which is its
   call's condition's today, so the addition is a simulation's own temperature
   in that place; it replaces the condition's in the request, so that a trim's
   simulations, alike at every temperature of a test, are one request and
   simulated once; and no deck sweeps the temperature inside an analysis, so a
   search over it is a simulation a temperature. A trim in a type joins the
   procedure and the figure that is measured after it; the general form, a
   bench's instance that reads another's result, is a dependency between calls
   that a plan doesn't have, and isn't proposed.
2. **A figure at a named point of an axis**, `at(figure, temperature = ...)`,
   for a requirement stated against a reference. Deferred until a requirement
   needs what an instance's `at = pvt(...)` doesn't give: it is a lookup with
   rules of its own, that the point is in every kept group exactly once, and
   what a missing one does.
3. **The names.** `peak_to_peak` is the usual word for the greatest less the
   least, where `range` names a list's positions and a limit's two ends in the
   docs and the request's `spread` what `sigma` measures; `greatest` and `least`
   are an existing type's fields, InputRecovery's; and `derived` leaves "figure"
   to mean a value, and what a type shows in a view. They, `over`, `per` and
   `points` are open until the reading test above has been run.

## Not proposed

- **One word for the request**, `variation(value, over = [...])`. It closes one
  request and adds one more pairing of a reduction with what it reduces, with a
  record of its own.
- **`over` alone, or the kept axes alone.** A test that later sweeps another
  axis then changes the reduction without a word, to the first or to the second
  of the example's three readings. With both lists the line states its shape and
  the edit is a choice in the spec's text. Its costs are a list more at each
  such expectation, and that an author can clear the error without deciding
  anything.
- **Groups of unlike points under one label**, allowed or allowed where a word
  says so. A spread of 24 inputs and one of three are two claims. The cost of
  refusing them is a test for each set: two for the comparator, and eight for a
  spec that means a spread within each gain code's own three inputs. No spec
  shows the need: none reduces over conditions, one formula of conditions in 19
  specs is a sum, and the comparator's contract is the spread over all its
  inputs.
- **A statement of what a requirement covers**, the ends that a reduction's axis
  must include. A test's conditions are part of what its spec states.
- **Collections held without a word**, `each` and `worst` left out and the
  label's `{}` deciding which. The word tells a reader that an expectation holds
  several values, which a path such as `headroom.voltages` doesn't, and the
  label is easier to get wrong than the word.
- **A form that records a figure without a limit.** One downstream expectation
  holds a limit of a figure that its doc calls reported; whether the limit is
  there to record it wasn't asked. The blocks' own floors of zero beside a
  budget aren't that: each checks a cost's measurement, by a decision
  ([decisions/specs.md](../../internal/decisions/specs.md#area-power-and-delay),
  "A block's costs are found by their labels."). A reduction records its
  members, so a table of them needs none.
- **Reductions nested in one expression**,
  `peak_to_peak(greatest(abs(x)), over = ...)`: read inside out, the first step
  neither named nor typed apart. A chain,
  `x.abs().greatest().peak_to_peak(...)`, has no place in a format without
  methods and that reserves no field's name. A list of steps beside the value,
  `reduce = [...]`, can't write `abs(mean(offsets.offset))`, the StrongARM's.
- **Reductions along an order, or over an existence**, in the spec: that a
  figure rises along an axis, or that some point of one meets several limits.
  Each is an algorithm, which a type holds where it drives the stimulus
  ([the survey](#requirements-of-blocks-that-arent-built)).
- **SQL as the spec's language.** The model is SQL's: `derived` is a `WITH`, the
  kept axes a `GROUP BY`, a reduction an aggregate, and the docs can say so. As
  the language it has no units or kinds; by its defaults a join drops the rows
  that don't match and a check of an empty result passes, where a group here is
  held to its plan; an aggregate gives a number where `sigma` gives an estimate
  with its bound; and it promises no order of a sum's steps, which a report's
  bytes depend on.
- **A database of runs**, with their times and their history, as an environment
  that keeps every simulation has. A result here is a function of what was
  simulated and is named by its content, a module's hash and a request's digest;
  an exploration's tables are a view of what a build made, and history is git's
  and a sweep's record's. A store that keeps every run would add to what is
  kept, which is the second problem above. Nor is a viewer, a notebook or a
  numerical library Ledare's own: a reader points one at the files.
- **The reduction in the type**, a result's own `kickback_range`: reductions are
  the spec's
  ([decisions/specs.md](../../internal/decisions/specs.md#expectations), "A test
  holds several values to one limit by stating it of every one of them ..."),
  and no type sweeps the temperature or the supply.

## Elsewhere

What other tools do, each as far as its source was read; none was run.

- Cadence's ADE Assembler evaluates an output at a point, across corners, across
  sweeps or across all, a reduction such as `ymax` around another output named
  by `calcVal`: the derived value. In the thread read, a variable swept inside a
  corner makes more corners, which a reduction across sweeps doesn't reduce
  over, and the answer given was to sweep it as a global variable: the
  comparator's paired axes in another tool (its community forum's threads, as
  [this one](https://community.cadence.com/cadence_technology_forums/f/custom-ic-design/49179/measurement-across-corners-sweeps-all-in-ade-assembler),
  through a search's summaries; the manual wasn't read).
- CACE reduces each parameter over all its conditions by a `calculation`, by
  default `minimum`, `maximum` and, of its typical value, `average` by its
  [datasheet format's description](https://cace.readthedocs.io/en/latest/reference/datasheet_format.html)
  and `median` by its source, as a review of this proposal read it. The
  description shows no grouping, which is every axis collapsed.
- PromQL's
  [aggregation operators](https://prometheus.io/docs/prometheus/latest/querying/operators/#aggregation-operators)
  take `without (labels)` for what is reduced or `by (labels)` for what is kept:
  `over` and `per`, of which a query writes one, or neither, every label then
  reduced.
- [cicwave](https://github.com/wulffern/cicwave), an open-source viewer of
  analog simulations' waveforms, reads Arrow IPC as Feather files and ngspice's
  raw files, pivots a long table's dimensions into families of waveforms, and
  serves an agent its plots and analyses over MCP (its repository and
  documentation, through a search's summaries). It chooses a reader by a file's
  extension, so whether it opens a Ledare `.arrow` as it is wasn't tried.
- A reference's temperature coefficient by the box method is its greatest output
  less its least anywhere in its range of temperature, over its output at 25
  degC and the range's span, as
  [TI's REF35](https://www.ti.com/lit/ds/symlink/ref35.pdf) states its own (its
  equation 1, as a review of this proposal read it): the spread is the figure,
  and its normalization is of values that the datasheet states.
