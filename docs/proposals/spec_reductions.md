<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: a spec holds figures across its conditions

Status: proposed on 2026-12-07. An end state, its worked examples and its open
questions, without steps: nothing is built, and the order of the work is not
decided here. The words `range`, `most`, `least`, `figures`, `points` and `at`
are placeholders ([Open questions](#open-questions)).
[Down to the waveform](#down-to-the-waveform) considers two other problems that
meet this one, exploring a circuit's simulations and the size of the cache,
which it leaves room for and doesn't design.

A downstream converter's comparator asked for it: its contract bounds the
kickback at every input, which its spec holds, and the kickback's
input-dependent part, the most less the least over the input range, which no
spec can hold, so its README states that figure by hand. The request proposed
one word, `spread(value, over = "common_mode")`. This proposal answers the class
of requirement instead, because the next block will ask for another reduction,
and a word for each would grow the format without bound.

## What a spec can't hold

An expectation is evaluated at one condition. A spec reduces many values to one
in four places, each with its own words and its own record in the report:

| The values are | Written as | Reduced by |
| -- | -- | -- |
| A collection in one result (cycles, codes, outputs) | a path across it | `each`, `every`, `sum` |
| Monte Carlo samples | `monte_carlo(...)` around the measure | `sigma`, `mean` |
| The cases of a gradient | `gradients(...)` around the measure | `threshold_sensitivity`, `current_factor_sensitivity` |
| The test's conditions | `conditions = ...` | nothing: each is held alone, and the summary keeps the worst |

So a requirement that relates conditions has no place: that a figure varies by
at most so much over an input range, a temperature range or a supply range; that
it stays within so much of its value at a reference condition; that some setting
of an axis reaches a value. Temperature and the supply are axes of the
condition, which no measurement type sweeps, so these can't move into a type
either.

One spelling exists today for a few points: an expectation reads several
measures, so a bench instance at each point and `max(...) - min(...)` of their
figures holds a spread.
`max(low.phase_margin, high.phase_margin) - min(low.phase_margin, high.phase_margin)`
in the Miller OTA's output swing test checked, ran and recorded 225 evaluations
(tried on main `4a60c1b08`, not kept). It doesn't reach a sweep of 24 points, or
a figure that is itself a collection.

## The model

A figure is a table: one value at each point of the axes that it varies over. An
expectation holds its value at every point that is left once its reductions have
collapsed the axes that they name. The axes come from three places, and each
keeps the reductions that mean something of it:

| Axis | Comes from | Reduced by |
| -- | -- | -- |
| A result's collection | the type's result, crossed by a path | `each` and `every` (held, not reduced), `sum`, and `most`, `least`, `range` |
| Samples | `monte_carlo(...)` | `sigma`, `mean` |
| Gradient cases | `gradients(...)` | the two sensitivities |
| The conditions' axes: corner, passive corner, temperature, supply, the block's own | the test's `conditions` | `range`, `most`, `least`, named by `over` |

The table is closed: a sum or a mean over conditions is refused, as corners are
no population and no requirement adds over temperature, and so is a range over
samples, which `sigma` states. A new reduction is an entry of this table, with
no syntax and no record of its own. What needs an algorithm, a fit, a spectrum
or a crossing, stays a measurement type's figure.

One rule decides the defaults: **what is implicit may only make a check
stricter, and what can weaken it is written.** Holding a figure at every point
is strict. Combining points can hide one, so every reduction is a word in the
file.

## What a spec writes

Most expectations don't change:
`at_least(open_loop.dc_gain, min_dc_gain, label = "dc_gain")` reads as it does,
and its author needs none of what follows. Paths, slices, `each`, `every`,
`sum`, the statistics and the two wrappers stay as they are. Five additions:

1. **An axis whose points set several values at once**, `points(...)`. The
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
   the spec names the axis, `input`. The format's table of cases chosen by an
   index axis is the same idea by column, as the current DAC's output levels are
   chosen; `points` writes it by row.

2. **`most`, `least` and `range` across a collection**, in `sum`'s grammar, an
   expression with one path across a collection:
   `most(abs(run.comparisons[1:].kickback))` is each run's largest kickback
   after the first comparison. The path shows the collection, as it does for
   `sum`, so a result's axes need no names.

3. **`range`, `most` and `least` over the conditions' axes**, with the axes that
   they collapse named: `range(worst, over = "input")`,
   `range(op.currents["VDD"], over = "temperature")`. The conditions that are
   alike in every other axis form a group, and each group gives one value.

4. **Named steps**, `figures = [name := <expression>]` in a test, between its
   measures and its expectations. An expression holds at most one reduction, as
   a statistic reads no statistic today, so a second reduction reads a figure
   that the first one bound. A figure is one value at each condition, and is
   read by the figures below it and by the expectations.

5. **A figure at a named point of an axis**,
   `at(figure, temperature = q("27 degC"))`, for a requirement stated against a
   reference: `abs(ref.out - at(ref.out, temperature = q("27 degC")))`. It
   selects by an axis's value, never by the figure's. An instance's
   `at = pvt(...)` gives the same for the corner, the temperature and the supply
   today, at the cost of an instance.

The comparator's test, with the two requirements that its README holds by hand:

```python
kicks = inputs + process * corner_inputs

"kickback": test(
    conditions = kicks,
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
```

Only the kickback needs a figure: it is eight comparisons a run, so two
reductions. The threshold on the hold capacitor, `run.offset`, is one value a
run, and its range is written in place.

## Worked examples

Each example is computed from figures that exist, to show what each reading of a
requirement gives, what a missing point does and what an added axis does.

### The comparator's kickback

The downstream README's table gives the kickback at the decision and the
threshold on the hold capacitor at 24 inputs at the nominal condition, three
inputs of each of eight gain codes. Its spec's report wasn't on disk, so the
eight comparisons of each run weren't read: that the table's figure is each
run's largest magnitude is assumed, and is the contract owner's to confirm.

Three readings of "the most less the least over the input range", against the
limit of 402.85 µV:

| Reading | Groups | Kickback | Threshold |
| -- | -- | -- | -- |
| Over the input points, a gain code and an input together | 1 of 24 | 280 µV | 354 µV |
| Over the input, within each gain code (the request's `over = "common_mode"`) | 8 of 3 | 170 µV | 192 µV |
| Over the gain code, at each input | 7 of 2, 10 of 1 | 122 µV | 180 µV |

The README states the first, 280 µV: 484 µV at code 110 at 0.75 of the supply to
764 µV at code 101 at 0.625. The request's own wording gives the second, as the
conditions that differ only in `common_mode` are each gain code's three. All
three pass the limit. **At a limit of 200 µV the first fails and the other two
pass**, which is the test that an author, a reader and the checker read one
requirement alike. The third reading's ten groups of one point each give a
spread of 0, which holds nothing.

What the example decides:

- The stimulus is one axis. `range(worst, over = "input")` reads as the
  requirement does, and a later edit that splits the gain code out of `input`
  leaves `over = "input"` naming no axis, an error. The same edit of four
  sweeps, with `over = "common_mode"`, gives 170 µV and no error.
- The report names the two points that set the value, code 110 at 0.75 and code
  101 at 0.625. A reviewer sees that they are of two gain codes, which a spread
  within a code can't be.
- A group of one point is refused.

The corners' ten points measure three inputs each, where the nominal condition
measures 24. One expectation over `kicks` gives a spread of 24 inputs and ten
spreads of 3 under one label ([Open questions](#open-questions)); their figures
aren't in the README, so none is computed here.

### A drift over temperature

No block bounds a drift, so the Miller OTA's supply current stands in: its
operating point's test measures it at 45 conditions on gf180mcuD, five corners,
three temperatures and three supplies
(`//blocks/miller_ota:miller_ota_gf180mcuD_report` of main `4a60c1b08`, before
layout).

| `range(op.currents["VDD"], over = ...)` | Groups | Least | Greatest |
| -- | -- | -- | -- |
| `"temperature"` | 15 of 3, a corner and a supply each | 1.83 µA | 3.29 µA |
| `["temperature", "supply"]` | 5 of 9, a corner each | 9.38 µA | 9.65 µA |
| every axis | 1 of 45 |  | 18.29 µA |

The readings differ by 5.6 times, and each is a requirement that a datasheet
states: a drift at a fixed supply, a variation over the operating range of one
part, and a total over parts.

**A missing point.** The greatest drift is at ss at 0.9 of the supply: 502.767,
504.101 and 506.058 µA at -40, 27 and 125 degC, 3.291 µA. Without the point at
125 degC the other two give 1.334 µA, 41 % of it. A group is therefore held to
the points that the test's conditions plan for it, not to those that returned: a
call that fails fails its group, which records the call's error and no value, as
a call without an extraction fails its condition before any expectation today.

**An added axis.** Had the test swept corners and temperatures alone, at the
nominal supply, `over = "temperature"` gives five groups and 2.71 µA. Adding
`supplies(0.9, 1.0, 1.1)` to its conditions gives fifteen groups and 3.29 µA,
without an edit of the expectation. For a drift that is the reading that the
requirement means. An author who meant the variation over the whole operating
range now checks 3.29 µA where that variation is 9.65 µA, and nothing fails.
This is the one place where the rule above is broken, an implicit change that
weakens a check, and it is the open question of `per` below.

### What stays as it is

Three expectations that cross a result's own axis read unchanged, and the model
says what each does:

- `at_most(every(cycles.cycles[1:].reset_high), 0.05 * condition().vdd, ...)`,
  the double tail's: the figure varies over the cycles after the first and over
  the conditions; nothing is reduced; it is held at every cycle, the worst
  recorded with its members.
- `within_relative(each(point.ratios), each(point.weights), r().max_ratio_error, label = "ratio_{}")`,
  the mirror bank's: two figures of one measure's result over the same outputs,
  matched by their keys, held at each, each a row of its own.
- `at_most(each(3 * sigma(curves.linearity)), ...)`, the current DAC's: the
  samples are reduced, by the statistic, and the codes are held, each a row.

## What a report keeps

A reduction over conditions records one measurement a group, at the condition
that its group shares, the collapsed axes absent, with:

- the axes that it collapsed and how;
- how many points its conditions planned for the group and how many returned;
- every member's point and value, as `Every.members` keeps a collection's;
- the points of the least and of the greatest.

The README's table of the kickback by input is then a rendering of the report.
The view and the checker say each such expectation back in words, with its
shape: "at each corner and supply (15 groups), the range over 3 temperatures of
the supply current". The spec's author is often an agent, and a spec is its own
judge, as a layout is not: nothing checks that a spec checks what was meant. So
what a reviewer verifies is the tool's reading of the spec, not its author's.

A report's condition records the nominal passive corner as an absent field
today. An axis that a reduction collapses or groups by needs each point's value
written, the nominal one too.

## Rules

- A reduction over conditions names the axes that it collapses, each one that
  its test's conditions sweep.
- Every group covers at least two points. A group is complete where every call
  that its conditions plan returned.
- An expression holds one reduction. A statistic of samples is the last one:
  what else is reduced is reduced of each sample first, as
  `sigma(range(offsets.offset, over = "temperature"))`, the spread of each
  sample's own drift. A sample is one part at every condition: "Sample k has
  seed k", and each device's mismatch is dealt from k and the device's identity
  ([simulations.md](../simulations.md#populations)).
- A selection is by an axis's value: one member, a range of positions, a key, or
  `at(...)`. Nothing selects by a figure's value, and a subset of the conditions
  is the test's `conditions`.
- Figures of two measures align on the conditions alone. Arithmetic between two
  measures' collections stays refused, as `each(curve.outp - curve.outn)` is
  today.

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

All 229 read unchanged. None reduces over conditions, and no block's README
states a figure across conditions by hand: the blocks' requirements were written
with their specs, so this corpus shows that the surface is kept, not that the
additions suffice. Nine of the twelve dicts name bench instances at fixed points
of what is an axis, the ends of an output's range (`low`, `high`) or a step's
direction (`up`, `down`); `points` could state those, and needn't. Five specs
sweep an axis of the block's own, and one formula of conditions is a sum, the
mirror bank's `matching`.

### Requirements of blocks that aren't built

From datasheet practice, not from a block: a reference, a regulator, an
oscillator and an amplifier beyond the OTAs, by how a spec would hold each.

| Class | Examples | Held by |
| -- | -- | -- |
| A value at every condition | accuracy over line, load and temperature; quiescent current | today's expectations |
| A statistic of samples | initial accuracy, offset | today's |
| A figure of one simulation | PSRR, noise, dropout, load transient, start-up | a measurement type |
| A range over an axis | a reference's box-method drift, line regulation, gain flatness over common mode | `range(..., over = ...)`, its normalization in the limit |
| A difference from a reference point | drift from 27 degC, load regulation between two loads | `at(...)` |
| Some point of an axis reaches a value | a tuning range that covers a band at every corner | `most` and `least` over the axis |
| A statistic of a figure across conditions | offset drift per part, a reference's drift over mismatch | a reduction inside the statistic |
| A slope along an axis | supply pushing, a drift in V/K | endpoints by `at(...)`; a fit is a gap |
| Monotonic, a fit or a crossing along a condition's axis | a thermal trip point, a curvature | a gap: no type sees across conditions |
| A setting found at one condition, used at the others | a trim at 27 degC measured over temperature | a gap of another kind: a stimulus that depends on another condition's result |
| An analysis that the simulator lacks | phase noise | not the format's |

Six of the eleven classes are held today or by the additions, and one by the
composition with a statistic that the rules allow. One is the simulator's. Three
are gaps, a slope's fit among them, and they are alike in one way: each needs
more than a reduction, an algorithm along a condition's axis or a dependency
between conditions. Neither is proposed here.

## Down to the waveform

Two other problems of Ledare's meet this one. Neither is designed here; this
section says what each asks of this design, so that it leaves room for both.

**Exploring a circuit.** Looking at a waveform today means reading a pool's
intermediate outputs, which are laid out for the runner and not for a reader: a
plot is an Arrow file named by its session's request's digest, and which measure
and condition it is of is in the pool's binary requests. The other way is a
Python script on `data_run`, as the blocks' bench tests are
([decisions/specs.md](../internal/decisions/specs.md#the-runner), "A block's
test or script that measures beyond its spec ..."). Nothing takes "this
instance, at these conditions, these nets" and gives something to query.

**The cache's size.** A plot is one float64 column a vector, uncompressed, and
every plot of every session is an output of its solver's action, so the cache
keeps it. On the machine that this was written on the disk cache held 257 GB on
2026-12-07, at its limit of 250 GB and seven days. How much of that is plots
wasn't measured. The direction is that a solver's action reduces what it writes
to what its measurement asks, so that the waveform is no output at all, which
today would remove the only way to explore.

### One table at three levels

The model reaches one level further down without another idea. An analysis's
sweep, its time, frequency or DC source, is an axis as a condition's are, and a
measurement type is the reduction along it:

| Level | A row is | Reduced from the level above by | Today |
| -- | -- | -- | -- |
| Waveforms | a point of one call's analysis's sweep | nothing | Arrow files, a plot each |
| Results | a call: a measure at a condition, of one sample | its measurement type, along the sweep | each type's result message, in a pool's `extracted.binpb` |
| Measurements | a group of conditions, today one | the spec's reductions | the report |

A type's reduction needs an algorithm, a crossing or a settling, so it is a
program, where the spec's are a closed list. What neither states is a query's.

### What this design takes from it

1. **A row has one identity at every level:** what was simulated, its block, its
   PDK, its netlist, the schematic's or the extracted one, its module with its
   content's hash, and of a sweep's variant its parameters; then its test and
   measure, the value of each axis of its condition, the nominal ones written,
   its sample, and whether its call returned. The three levels' tables join by
   it, and a sweep's variants are axes of a query as a condition's are: the
   widths that meet a phase margin, ordered by their current, is a question of a
   sweep's results. A report's head and condition and a pool's request each hold
   parts of it today, in forms of their own.
2. **Every planned call is a row with its status, at every level**, as a
   reduction's group is held to its plan above. A table of the calls that
   returned alone gives the 1.334 µA.
3. **A spec reads results and never a waveform**, which holds today and stays:
   it is what lets a check's waveforms stop being outputs. What else reads a
   pool's plots today, each of which needs its answer before they go: a search's
   advances, each call's extraction, a spec view's show calls and its saved
   curves, the bench view, and sign-off's readings of an activity's period.
4. **A raw waveform is a result as another is:** a library type that returns its
   analysis's vectors, each a collection over the sweep. Exploring then needs no
   machinery of its own: its tables are results, some of whose collections are
   long. A spec could read one with the reductions across a collection,
   `range(wave.voltages["out"])`, and ordinarily doesn't: what a spec holds is a
   type's named figure. Whether a spec may is open.
5. **A call's sweep is its own.** A solver steps a transient as it must, so two
   calls' waveforms needn't share a point, and they meet only through an
   interpolation that is stated. Nothing in a spec pairs two calls' waveforms
   point by point: the rules above refuse it of any two collections, and a
   figure is one value a condition before a reduction over conditions reads it.
   What compares waveforms across calls is a calculator's
   ([Exploring](#exploring)).
6. **A figure is measured of the solver's own points.** A curve that is reduced
   to be drawn, a window at a resolution, is drawn and never measured.

### Exploring

A file in the bench's and the spec's language that states what a test states
without its expectations, conditions and measures of a bench, and a tool that
makes tables of it: the calls with their identity and status, each measure's
results, and the waveforms of the measures that return them. They are Arrow. A
question that a spec's words can't ask is asked of them, and a figure that is
worth holding is then written in a spec, or as a type.

Two things ask, each of its own level:

- **SQL, of the results and the measurements**, by an engine that reads Arrow,
  which is where SQL belongs ([Not proposed](#not-proposed)): choosing, grouping
  and comparing calls, conditions and a sweep's variants.
- **A calculator, of the waveforms.** A crossing, a settling or a phase margin
  is no query. A calculator's function of a family of waveforms, one figure a
  call, is what a measurement type is; what exploring adds is a reduction that
  no type declares, of waveforms that exist, without simulating again. Its
  functions can be the closed list that a solver's reductions are of
  ([Reduced solver outputs](#reduced-solver-outputs)): one list, which a type's
  request names, the kernel runs and an exploration applies.

Ledare gives the files and builds no viewer of them beyond its views' curves. A
plot is an Arrow IPC file already, a float64 column a vector, a complex vector's
two parts, each vector's name and kind and the plot's name in its metadata
([simulations.md](../simulations.md#what-every-simulation-keeps-of-its-operating-point)),
which is Feather's format, so that a viewer of waveforms that reads it opens a
plot. What an exploration adds is the table that says which call each plot is
of. Whether an existing viewer opens Ledare's plots as they are wasn't tried
([Elsewhere](#elsewhere)).

Where it runs decides what is cached:

- **As Bazel targets of a scratch package**, as a sweep's are
  ([sweeps.md](../sweeps.md)): planned, solved and budgeted as a check's, a
  request that a check simulated a cache hit. Its plots are then in the cache,
  which is the second problem.
- **The same, its raw plots marked so that the cache doesn't keep them**
  (Bazel's `no-cache` tag; documented, not tried). They stay in the worktree's
  output base until it is cleaned. A request for raw vectors saves more than a
  check's does, so it shares no session with a check either way, and what isn't
  cached is only a repeat of the same exploration.
- **Outside Bazel**, a tool that simulates in process as `data_run` does: no
  cache, no scheduling across cores, one call at a time.

Recommended for whoever designs it: the second.

### Reduced solver outputs

A solver's action depends on its request, its models and its solve program
alone, "not on bench, spec, measurement type or waveform analysis code", and
path mapping keys it by its request, so that one session serves every pool,
block and branch
([simulations.md](../simulations.md#bazel-ownership-and-caching)). A reduction
inside it has two forms:

- **The reduction as data in the request**, of a closed list that the kernel
  runs: a value at a time, a crossing, an extreme or an integral over a window,
  samples at stated times, a window at a resolution for a curve that a view
  draws. The action stays keyed by its request.
- **The type's program run in the action**, which keys every session on its
  type's code.

The first is this proposal's choice a level down: a closed list for what is
cached and judged, a program or a query for the rest. The same list serves an
exploration's calculator, so that a reduction tried on a raw waveform is the one
that a type then asks of the solver. Either way a change of what a type reads of
a waveform simulates again, where today it extracts again alone. So a type is
developed by exploring, on raw waveforms, and its reductions are then fixed. A
search's advance reads its stage's results, so a reduced output holds what the
advance reads; and a view's curves, which are trimmed to 2 MB a check today, are
a reduction too, of what is drawn alone: every figure is of the solver's points,
in the action that has them.

## Open questions

1. **Whether a reduction states the axes that it keeps**, `per = [...]` beside
   `over`, every swept axis in one of the two. It makes an added axis an error
   where it is otherwise a silent weakening (above: 3.29 µA where 9.65 µA was
   meant). Against it: the lists are read at every expectation (`over` and `per`
   named six axes of the comparator before `input` was one), an agent clears the
   error by adding the axis to `per`, which decides nothing, and a named point
   axis already makes the comparator's edit an error. The alternative is the
   reverse default, the kept axes named and a new one pooled, which fails loudly
   and states a requirement that few mean (18.29 µA). Recommended: `over` alone,
   with the shape said back and recorded, and this question put to readers.
2. **Groups of unlike coverage under one label.** The comparator's spread is of
   24 inputs at the nominal condition and of 3 at each corner point. Either the
   checker refuses groups that don't cover the same points, and the comparator
   writes two tests, each honest about what it spreads over, at the cost of
   stating the shared expectations twice or measuring twice; or it allows them
   and the report and the summary state each group's coverage, which a reviewer
   must read. Whether two tests that measure one instance at the same conditions
   share their simulations wasn't checked.
3. **Whether a result's collection still needs `each` or `every` written.** By
   the rule above it needn't: holding at every member is strict. Recommended:
   keep them, as they tell a reader at the expectation that it holds several
   values.
4. **A figure that nothing judges.** The downstream spec's `excursion` is
   documented as reported, and holds a limit to be recorded. Recommended: a
   figure is recorded as information, without a limit.
5. **What reads a cold reader.** Before any of this is built: an agent that has
   read only the public docs is given specs in this form and asked what each
   checks, the comparator's at 200 µV among them.
6. **The words.** `range` also names a list's positions and a limit's two ends
   in the docs, `figures` what a type shows in a view, and the request's
   `spread` what `sigma` measures.
7. **A type that sees across a condition's axis**, and a stimulus that depends
   on another condition's result: the survey's gaps, for when a block needs one.
8. **Whether a spec may reduce one call's waveform in place**, or only an
   exploration may ([Down to the waveform](#down-to-the-waveform)). A spec that
   does is a measurement written in the spec, which a type is for. Across calls
   it is refused either way, as two calls' sweeps needn't share their points.
9. **Where an exploration runs and what of it is cached**, and whether a
   solver's reductions are data or a type's program: the two designs that this
   proposal leaves room for.

## Not proposed

- **One word for the request**, `variation(value, over = [...])`. It closes one
  request and adds a fifth pairing of a reduction with what it reduces.
- **Reductions nested in one expression**, `range(most(abs(x)), over = ...)`:
  read inside out, the first step neither named nor recorded. A chain,
  `x.abs().most().range(...)`, has no place in a format without methods and that
  reserves no field's name. A list of steps beside the value, `reduce = [...]`,
  can't write `abs(mean(offsets.offset))`, the StrongARM's.
- **SQL as the spec's language.** The model is SQL's: `figures` is a `WITH`, the
  kept axes a `GROUP BY`, a reduction an aggregate, and the docs can say so. As
  the language it has no units or kinds, drops unmatched rows and passes an
  empty result, gives a number where `sigma` gives an estimate with its bound,
  and promises no order of a sum's steps, which a report's bytes depend on.
- **A table of a check's results to query**, as this proposal's first step or as
  part of it. It is how a circuit is explored
  ([Down to the waveform](#down-to-the-waveform)), which the spec's fixed
  vocabulary doesn't serve, and it needs each planned call's row with its status
  and units, not the calls that returned alone.
- **A database of runs**, with their times and their history, as an environment
  that keeps every simulation has. A result here is a function of what was
  simulated and is named by its content, a module's hash and a request's digest;
  an exploration's tables are a view of what a build made, and history is git's
  and a sweep's record's. A store that keeps every run is also the cache's size
  again. Nor is a viewer, a notebook or a numerical library Ledare's own: a
  reader points one at the files.
- **The reduction in the type**, a result's own `kickback_range`: reductions are
  the spec's ([decisions/specs.md](../internal/decisions/specs.md#expectations),
  "A test holds several values to one limit by stating it of every one of them
  ..."), and no type sweeps the temperature or the supply.

## Elsewhere

- Cadence's ADE Assembler evaluates an output at a point, across corners, across
  sweeps or across all, a reduction such as `ymax` around another output named
  by `calcVal`: the named step. Its groupings are fixed, with no reduction over
  one chosen variable, and a variable swept inside a corner counts as more
  corners, the comparator's paired axes in another tool (from its community
  forum's threads; the manual wasn't read).
- CACE reduces each parameter over all its conditions by a `calculation`,
  `minimum`, `average` or `maximum` by default, with no grouping in its
  datasheet format's description: `over` of every axis.
- PromQL has both conventions, `without (labels)` for what is reduced and
  `by (labels)` for what is kept. `over` is `without`.
- cicwave, an open-source viewer of analog simulations' waveforms, reads Arrow
  IPC as Feather files and ngspice's raw files, pivots a long table's dimensions
  into families of waveforms, and serves an agent its plots and analyses over
  MCP (from its repository and documentation; not run).
- A reference's temperature coefficient by the box method is its greatest output
  less its least anywhere in the range, over the nominal and the span: the range
  is the conventional figure, its normalization the limit's.
