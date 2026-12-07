<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a spec holds figures across its conditions

Status: proposed on 2026-12-07. An end state, its worked examples and its open
questions, without steps: nothing is built, and the order of the work is not
decided here. The words `range`, `most`, `least`, `over`, `per`, `figures` and
`points`, and the axes' names, are placeholders
([Open questions](#open-questions)).
[Down to the waveform](#down-to-the-waveform) states two other problems that
meet this one, exploring a circuit's simulations and the size of the cache, and
what they ask of this design; each is a proposal of its own to write.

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
places, each with its own words and its own record in the report:

| The values are | Written as | Handled by |
| -- | -- | -- |
| A collection in one result (cycles, codes, outputs) | a path across it | `each` and `every`, which hold each member; `sum`, which adds them |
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
([ota_low_offset.spec](../../blocks/ota/ota_low_offset.spec)). And an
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
| A result's collection | the type's result, crossed by a path | `sum`, and `most`, `least`, `range`; `each` and `every` hold it, unreduced |
| Samples | `monte_carlo(...)` | `sigma`, `mean` |
| Gradient cases | `gradients(...)` | the two sensitivities |
| The conditions' axes: corner, passive corner, temperature, supply, the block's own | the test's `conditions` | `range`, `most`, `least`, with the axes named |

The table is closed, and what it leaves out is refused: a sum or a mean over
conditions, as corners are no population, and a range over samples, whose spread
is `sigma`'s to estimate. A new reduction is an entry of this table, with no
syntax and no record of its own. What needs an algorithm, a fit, a spectrum or a
crossing, stays a measurement type's figure.

A figure has a unit and the axes that it keeps, and the checker types both:

- **Its unit.** `most` and `least` give their argument's. `range` gives the
  greatest less the least, a difference in the unit in which an expectation's
  margin is one today: in K of degC, in dB of a level. Its argument is a
  quantity, never a bool, and a member that isn't a number makes the result one
  that no limit passes.
- **Its axes.** Those of its test's conditions that no reduction has collapsed,
  and its measure's samples where the measure is `monte_carlo(...)`'s. A figure
  that keeps samples is read by `sigma` or `mean` alone, as such a measure is
  today. A reduction over conditions of a gradient's cases is refused.

One rule decides the defaults: **what is implicit may only make a check
stricter, and what can weaken it is written.** Holding a figure at every point
is strict. Combining points can hide one, so every reduction is a word in the
file, and a reduction over conditions writes both the axes that it collapses and
those that it keeps.

## What a spec writes

Most expectations don't change:
`at_least(open_loop.dc_gain, min_dc_gain, label = "dc_gain")` reads as it does,
and its author needs none of what follows. Paths, slices, `each`, `every`,
`sum`, the statistics and the two wrappers stay as they are. Four additions:

1. **`most`, `least` and `range` across a collection.** Their operand is
   `sum`'s, an expression with one path across a collection:
   `most(abs(run.comparisons[1:].kickback))` is each run's largest kickback
   after the first comparison. The path shows the collection, so a result's axes
   need no names. They stand where `sum` stands, an expectation's whole value,
   or a figure's (below); not inside `each` or `every`, whose crossing they
   would take; and, as `sum`, neither of a statistic nor of a collection of
   none. `most` and `least` record the member that set them, as `every` records
   the one nearest failing, and `range` both.

2. **`range`, `most` and `least` over the conditions' axes.** `over` names the
   axes that it collapses and `per` those that it keeps, and every axis of the
   conditions that its argument still varies over is in one of the two:
   `range(op.currents["VDD"], over = "temperature", per = ["corner", "supply"])`.
   The conditions that are alike in every axis of `per` form a group, and each
   group gives one value. `per` is left out where no axis is kept. A test that
   later sweeps another axis makes the reduction an error until its author says
   which list the axis is in. Where several expectations share the two lists, a
   spec may bind them once; how is open.

3. **Named steps**, `figures = [name := <expression>]` in a test, between its
   measures and its expectations. An expression holds at most one reduction, as
   a statistic reads no statistic today, so a second reduction reads a figure
   that the first one bound. A figure is read by the figures below it and by the
   expectations, and isn't recorded for being bound.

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
   the spec names the axis, `input`. Every table of one axis's name has the same
   columns, a point is its row's values, and the tables share the points whose
   rows are equal. A column is read and is no axis: it stands in no `over` or
   `per`, and no product sweeps its name beside the table, as a test sweeps a
   name once today.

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
    figures = [worst := most(abs(run.comparisons[1:].kickback))],
    expect = [
        within(every(run.comparisons[1:].kickback), q("0 V"), r().max_kickback, label = "kickback"),
        within(every(run.comparisons[1:].excursion), q("0 V"), r().max_excursion, label = "excursion"),
        within(run.offset, q("0 V"), r().max_kickback, label = "offset_on_hold"),
        within(run.input_drift, q("0 V"), r().max_drift, label = "drift"),
        at_most(range(worst, over = "input"), r().max_kickback_variation, label = "kickback_variation"),
        at_most(range(run.offset, over = "input"), r().max_kickback_variation, label = "offset_variation"),
    ],
),
"kickback_at_corners": test(
    conditions = process * corner_inputs,
    measures = [run := bench().kicked],
    figures = [worst := most(abs(run.comparisons[1:].kickback))],
    expect = [
        within(every(run.comparisons[1:].kickback), q("0 V"), r().max_kickback, label = "kickback"),
        ...
        at_most(
            range(worst, over = "input", per = ["corner", "temperature"]),
            r().max_kickback_variation,
            label = "kickback_variation",
        ),
    ],
),
```

Only the kickback needs a figure: it is eight comparisons a run, so two
reductions. The threshold on the hold capacitor, `run.offset`, is one value a
run, and its range is written in place. The second test's ten groups, a corner
and a temperature each, are of three calls each.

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
agree where a run's comparisons are of one sign, which the table can't show.

Three groupings of "the most less the least over the input range", as arithmetic
on the table, against the limit of 402.85 µV:

| Grouping | Groups | Kickback | Threshold | By the rules below |
| -- | -- | -- | -- | -- |
| Over the input points, a gain code and an input together | 1 of 24 | 280 µV | 354 µV | accepted |
| Over the input, within each gain code (the request's `over = "common_mode"`) | 8 of 3 | 170 µV | 192 µV | refused: each code's three inputs are other inputs |
| Over the gain code, at each input | 7 of 2, 10 of 1 | 122 µV | 180 µV | refused: ten groups of one point, and the pairs of other codes |

The README states the first, 280 µV: 484 µV at code 110 at 0.75 of the supply to
764 µV at code 101 at 0.625. The request's own wording gives the second, as the
conditions that differ only in `common_mode` are each gain code's three. All
three figures are under the limit. **At a limit of 200 µV the first is over it
and the other two are under**, in both columns, which is the test that an
author, a reader and the checker read one requirement alike.

What the example decides:

- The stimulus is one axis. `range(worst, over = "input")` reads as the
  requirement does, and a later edit that splits the gain code out of `input`
  leaves `over = "input"` naming no axis, an error.
- Of four sweeps, `over = "common_mode"` alone is an error: the gain's three
  axes are in neither list. In `over` with it they give the first grouping. In
  `per` they give the request's, which is refused, as its groups cover unlike
  inputs; a spec that means a spread within each code states each code's three
  inputs as a test ([Open questions](#open-questions)).
- The report names the two points that set the value, of the kickback code 110
  at 0.75 and code 101 at 0.625. A reviewer sees that they are of two gain
  codes, which a spread within a code can't be.

The corners' figures aren't in the README, so none is computed here.

### A range over temperature

No block bounds a figure's range over its temperatures, so the Miller OTA's
supply current stands in: its operating point's test measures it at 45
conditions on gf180mcuD, five corners, three temperatures and three supplies
(`//blocks/miller_ota:miller_ota_gf180mcuD_report` of main `4a60c1b08`, before
layout).

| `range(op.currents["VDD"], ...)` | Groups | Least | Greatest |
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
  fifteen is smaller. Nothing in a spec says what a requirement covers, of any
  expectation today; a range feels it most, as its ends set it
  ([Open questions](#open-questions)).
- *Another group plans it.* Two groups of three points each, of unlike points,
  are two claims under one label.

### What stays as it is

Three expectations that cross a result's own axis read unchanged, and the model
says what each does:

- `at_most(every(cycles.cycles[1:].reset_high), 0.05 * condition().vdd, ...)`,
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

A reduction over conditions records one measurement a group, at the condition
that its group shares, the collapsed axes absent, with:

- the axes that it collapsed and those that it kept;
- the points that its conditions planned for the group, each by its values;
- every member's point and value, as `Every.members` keeps a collection's, and
  where the member's figure is a collection's `most` or `least`, the key that
  set it;
- the points of the least and of the greatest, of members that tie the first in
  the conditions' order.

A group is evaluated whole, from every call that its plan names. A check's cases
are dealt to its shards by test and condition today; a group is one case.

The README's table of the kickback by input is then a rendering of the report.
The view and the checker say each such expectation back in words, with its
shape: "at each corner and supply (15 groups), the range over 3 temperatures of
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
  measure's figure, those of its test's conditions; of a figure that a reduction
  bound, those of that reduction's `per`. An axis that the argument doesn't vary
  over is an error in either list. Of the condition's own axes, a test's
  conditions have each that any of their products states, a product that states
  none of one being at its nominal value. Of the block's own, they have each
  that every product sweeps, as an expression reads one today; a test in which
  only some products sweep one holds no reduction over conditions.

- **Its points.** A point of an axis is a value of it as the runner resolves the
  test's conditions today: two values that are equal in one unit are one point,
  and so are two supplies that the PDK's cap makes one.

- **Its groups.** Every group covers the same points of the collapsed axes, by
  their values, not their count, and at least two. A spec that spreads over
  unlike sets, as the comparator's nominal condition and its corners, states
  each as a test of its own, with a verdict of its own.

- **Its plan.** A group is held to the points that its test's conditions plan,
  each of which gives its value: a call that fails, an extraction that is
  refused or a figure that is left unset prevents a pass, by failing the build
  or by the group's record of the error in place of a value.

- **Its argument.** It is evaluated at each condition, of the measures that it
  reads there, as an expectation's value is today, and then reduced. It reads at
  most one measure of samples, as a statistic's does. A value that varies over
  no condition, the layout's size or a figure of a test without conditions, has
  no axis to name and so no reduction.

- **What reads a collapsed axis.** An expectation's limit, and what stands
  outside a reduction in its value, read no collapsed axis, themselves or
  through a formula, and no column of a collapsed table of points: after a
  reduction over the supply, `condition().vdd` has no one value, and neither has
  a formula of it. Inside the reduction each condition's own is read, as
  `range(op.currents["VDD"] / condition().vdd, ...)`.

- **One reduction an expression.** A statistic of samples is the last: what else
  is reduced is reduced of each sample first, in a figure, which is then one
  value a sample and a kept group:

  ```python
  figures = [drift := range(offsets.offset, over = "temperature", per = "corner")],
  expect = [at_most(3 * sigma(drift), r().max_offset_drift_3sigma, label = "offset_drift_3sigma")],
  ```

  It is the spread of each part's own drift, at each corner, an estimate that is
  held by its bound as every statistic is; nothing reduces an estimate. A sample
  is one part at every condition: "Sample k has seed k", and each device's
  mismatch is dealt from k and the device's identity
  ([simulations.md](../simulations.md#populations)).

- **Selection.** A collection keeps today's positions, slices and keys. The
  conditions have none: a subset of them is the test's `conditions`. Nothing
  selects by a figure's value.

- **Two collections.** Arithmetic between two paths across collections stays
  refused, as `each(curve.outp - curve.outn)` is today.

## Survey

### The blocks' specs

Every expectation of the 19 specs under `blocks/`, by its value's form:

| Value | Count |
| -- | -- |
| A figure of a measure, or arithmetic of them | 119 |
| The layout's size | 23 |
| `every` across a collection, 2 of a statistic | 21 |
| `each` across a collection: 2 of a statistic, 4 of a gradient sensitivity, 1 with a limit of each key's own | 18 |
| `each` of a dict written in the file | 12 |
| `sum` across the layout's coupling | 3 |
| `sigma` or `mean` of samples | 21 |
| A gradient sensitivity | 12 |
| Total | 229 |

All 229 read unchanged, and none reduces over conditions. So this corpus shows
that the surface is kept, not that the additions suffice. The blocks' READMEs
report figures across conditions, as the Miller OTA's offset of a sizing
experiment, "-0.70 to -1.73 mV over the conditions", and the OTA's noise's
sensitivity to its band, "across PVT"; a limit on a figure's spread across
conditions that a README holds in a spec's place wasn't looked for in each, and
none was met. Nine of the twelve dicts name bench instances at fixed points of
what is an axis, the ends of an output's range (`low`, `high`) or a step's
direction (`up`, `down`); `points` could state those, and needn't. Five specs
sweep an axis of the block's own, and one formula of conditions is a sum, the
mirror bank's `matching`, whose groups over the temperature would be of three
points and of one, and so refused.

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
| A range over an axis | a reference's box-method drift, line regulation, gain flatness over common mode | `range`; a limit that is normalized is stated of a reference and a span that the spec states, as it reads no collapsed axis |
| The extremes of an axis stand about a value | a tuned frequency's least below a band and its greatest above it | `most` and `least`; that they bracket the band, not that a setting reaches each frequency in it |
| A statistic of a figure across conditions | offset drift per part, a reference's drift over mismatch | a reduction of each sample, then the statistic |
| One setting that meets several limits together | a trim code that gives the frequency and the current | a gap: each figure's extreme may be at another setting |
| The share of parts that pass at every condition | a yield over the operating range | a gap: no statistic is of a pass, and a statistic at each condition isn't it |
| A slope, a fit, a crossing or an order along a condition's axis | the worst local slope, a curvature, a thermal trip point, a monotonic tuning curve | a gap: a series in order, which no type sees across conditions |
| A setting found at one condition, used at the others | a trim at 27 degC measured over temperature | a gap: a stimulus that depends on another condition's result |
| An analysis that Ledare's interface lacks, which has `Op`, `Dc`, `Ac`, `Tran` and `Noise` | an oscillator's phase noise | not the format's |

The first four are held today, the next three by the additions. The gaps are of
four kinds: a series in order, some setting that satisfies a conjunction, a
statistic of a pass, and a dependency between measurements. None is in the table
of reductions above, and none is proposed here. They bound what this proposal
closes, and to a block that needs one they matter more than what it does close.

## Down to the waveform

Two other problems of Ledare's meet this one. Each is a proposal of its own to
write; this section states them and what they ask of this design, so that it
leaves room for both.

**Exploring a circuit.** A waveform is looked at today in the verification
view's saved vectors, within its budget, or by reading a pool's intermediate
outputs, which are laid out for the runner and not for a reader: a plot is an
Arrow file, `<seed>_<index>.arrow`, in a directory named by its session's
request's digest, and which measure and condition it is of is in the pool's
binary requests. A question of them is a Python script on `data_run`, as the
blocks' bench tests are
([decisions/specs.md](../internal/decisions/specs.md#the-runner), "A block's
test or script that measures beyond its spec ..."). Nothing takes "this
instance, at these conditions, these nets" and gives something to query.

**The cache's size.** A plot is one float64 column a vector, uncompressed, and
every plot of every session is an output of its solver's action, so the cache
keeps it. On the machine that this was written on, `du -sh` of the disk cache
gave 257G on 2026-12-07, above its configured thresholds of collection,
`--experimental_disk_cache_gc_max_size=250G` and
`--experimental_disk_cache_gc_max_age=7d`. That is the whole cache: how much of
it is plots wasn't measured, so it is no estimate of what a change would save.
The direction is that a solver's action reduces what it writes to what its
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
`at = pvt(...)` simulates at another condition than its test's. A group cites
several calls. A call that failed has a status and perhaps no plot. So what
joins the levels is links that are written, a verdict to its calls and a call to
the plots that it read and the condition that they were simulated at; and what
was simulated, a block, its netlist and a sweep's variant's parameters, is the
call's to name, as a session is shared.

### What this design takes from it

1. **A verdict is traced.** A measurement names its calls, and a call the plots
   that it read. A sweep's variants are then axes of a question as a condition's
   are: the widths that meet a phase margin, ordered by their current, is a
   question of a sweep's results.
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
conditions and a sweep's variants. A waveform's crossing or settling is no
query: it wants a calculator, whose function of a family of waveforms, one
figure a call, is what a measurement type is. A raw waveform could be a result,
of a library type that returns its analysis's vectors, if a raw vector can't
then enter an ordinary spec. Ledare's plots are Arrow IPC files already, a
float64 column a vector, a complex vector's two parts, the names and kinds in
the metadata
([simulations.md](../simulations.md#what-every-simulation-keeps-of-its-operating-point)),
which is Feather's format, so that an existing viewer may open one
([Elsewhere](#elsewhere); not tried). It could run as Bazel targets of a scratch
package, as a sweep's do ([sweeps.md](../sweeps.md)), its solver's actions that
write raw plots tagged `no-cache` so that the cache doesn't keep them (a tag of
Bazel's
[common attributes](https://bazel.build/reference/be/common-definitions#common-attributes);
not tried), or outside Bazel, in process, as `data_run` does.

*Reduced solver outputs.* A solver's action depends on its request, its models
and its solve program alone, "not on bench, spec, measurement type or waveform
analysis code", and path mapping keys it by its request
([simulations.md](../simulations.md#bazel-ownership-and-caching)). A reduction
inside it is either data in the request, of a closed list that the kernel runs,
or the type's program run in the action. The risks to weigh before either:

- Today a change of what a type computes from the vectors that it saved extracts
  again alone; a change of what it saves, or of a search's advance, simulates
  again already. With the reduction in the action, the first simulates again
  too.
- The kernel is an input of each solver's action that runs it. A list of
  reductions that grows changes the kernel, and with it the key of every session
  that it solves.
- The gain isn't known. What to measure first, on existing types and a staged
  search among them: the bytes that plots keep, how often a session is reused,
  and how often a type extracts again from a session that it has.

## Before any of it is built

A test of reading and of writing, on a designer and on an agent that has read
only the public docs, each given the comparator's table of 24 points and one
requirement, that the kickback's spread over the input range is at most 200 µV:

- write the check, predict its verdict, and name the two points that set it;
- then say what changes when a supply is added, when a planned end point is
  removed, when a solve fails, and when two groups have as many points of unlike
  values;
- for the statistic, two parts whose worst temperatures differ, the figure of
  each part worked by hand;
- a kickback of both signs, where its magnitude's spread and its own differ.

A wrong answer says whether the requirement or the language was misread. And the
comparator's owner confirms what the README's one kickback a run is.

## Open questions

1. **`per`.** This proposal requires it: every axis that the argument varies
   over is in `over` or in `per`, `per` left out where none is kept. It is the
   owner's to decide, as it costs every reader a list (`over` and `per` named
   six axes of the comparator before `input` was one) and an agent can clear the
   error by adding the axis to `per` without deciding anything. For it: the rule
   above has no exception, an added axis is a choice that the spec's text
   records where a review reads it, and the example's 3.29 µA and 9.65 µA are
   two requirements that an author may mean. The alternatives are `over` alone,
   which takes the first without a word, and the kept axes alone, a new axis
   pooled, which takes the second without one.
2. **Groups of unlike points.** This proposal refuses them. The cost is a test
   for each set: two for the comparator, and eight for a spec that means a
   spread within each gain code's own three inputs. The alternative allows them
   and states each group's coverage in the report and the summary, which a
   reviewer must then read.
3. **What a requirement covers.** A test's conditions are its plan, and nothing
   says that a plan reaches the ends that a requirement promises, for any
   expectation today. Whether a reduction over a numeric axis states the ends
   that it must include, from the use's requirements, so that a plan without
   them is refused.
4. **A figure that nothing judges.** The downstream spec's `excursion` holds a
   limit, and its doc calls it reported. Recommended: a form that records a
   value with no limit and no verdict, written where an author wants one; a
   figure isn't recorded for being bound.
5. **A figure at a named point of an axis**, `at(figure, temperature = ...)`,
   for a requirement stated against a reference. Deferred until a requirement
   needs what an instance's `at = pvt(...)` doesn't give: it is a lookup with
   rules of its own, that the point is in every kept group exactly once, and
   what a missing one does.
6. **Whether a result's collection still needs `each` or `every` written.** By
   the rule above it needn't: holding at every member is strict. Recommended:
   keep them, as they tell a reader at the expectation that it holds several
   values, and each records them its own way.
7. **The words.** `range` also names a list's positions and a limit's two ends
   in the docs, `figures` what a type shows in a view, and the request's
   `spread` what `sigma` measures. The condition's own axes need names for the
   two lists: the conditions' words are `corners`, `passive_corners`,
   `temperatures` and `supplies`.
8. **The survey's gaps**: a series in order, a setting that meets several limits
   together, the share of parts that pass everywhere, and a stimulus that
   depends on another condition's result, for when a block needs one.

## Not proposed

- **One word for the request**, `variation(value, over = [...])`. It closes one
  request and adds one more pairing of a reduction with what it reduces, with a
  record of its own.
- **Reductions nested in one expression**, `range(most(abs(x)), over = ...)`:
  read inside out, the first step neither named nor typed apart. A chain,
  `x.abs().most().range(...)`, has no place in a format without methods and that
  reserves no field's name. A list of steps beside the value, `reduce = [...]`,
  can't write `abs(mean(offsets.offset))`, the StrongARM's.
- **SQL as the spec's language.** The model is SQL's: `figures` is a `WITH`, the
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
  the spec's ([decisions/specs.md](../internal/decisions/specs.md#expectations),
  "A test holds several values to one limit by stating it of every one of them
  ..."), and no type sweeps the temperature or the supply.

## Elsewhere

What other tools do, each as far as its source was read; none was run.

- Cadence's ADE Assembler evaluates an output at a point, across corners, across
  sweeps or across all, a reduction such as `ymax` around another output named
  by `calcVal`: the named step. In the threads read, its groupings were those
  four, with none over one chosen variable, and a variable swept inside a corner
  counted as more corners, the comparator's paired axes in another tool (its
  community forum's threads, as
  [this one](https://community.cadence.com/cadence_technology_forums/f/custom-ic-design/49179/measurement-across-corners-sweeps-all-in-ade-assembler),
  through a search's summaries; the manual wasn't read).
- CACE reduces each parameter over all its conditions by a `calculation`,
  `minimum`, `average` or `maximum` by default; its
  [datasheet format's description](https://cace.readthedocs.io/en/latest/reference/datasheet_format.html)
  shows no grouping, which is every axis collapsed.
- PromQL's
  [aggregation operators](https://prometheus.io/docs/prometheus/latest/querying/operators/#aggregation-operators)
  take `without (labels)` for what is reduced or `by (labels)` for what is kept:
  `over` and `per`, of which a query writes one.
- [cicwave](https://github.com/wulffern/cicwave), an open-source viewer of
  analog simulations' waveforms, reads Arrow IPC as Feather files and ngspice's
  raw files, pivots a long table's dimensions into families of waveforms, and
  serves an agent its plots and analyses over MCP (its repository and
  documentation, through a search's summaries).
- A reference's temperature coefficient by the box method is its greatest output
  less its least anywhere in the range, over the nominal and the span, as
  [TI's REF35](https://www.ti.com/lit/ds/symlink/ref35.pdf) states its own
  (through a search's summary): the range is the figure, and its normalization
  is of values that the datasheet states.
