<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: decibels, ratios and tolerances that mean one thing

Status: accepted on 2026-12-10, from a design discussion with the lead, and
built on 2026-12-11, then closed: steps 0 to 8 are built, each below, the last
in #435, and the durable decisions are recorded in
`docs/internal/decisions/specs.md` and `docs/internal/decisions/signoff.md`.
Both open questions were settled by step 0 ([below](#open-questions)). The
sections below keep the proposal's text as written before and during the work,
its citations of the code as they stood then. It replaces the guard on a
difference of levels that #305 drafted and #389 built, both closed unmerged.

- **Proposal** (#395, `f98498ba9`).
- **Step 0, the agent half** (2026-12-10, no PR): two agents, one Claude Opus
  and one GPT, that read only the public docs and a draft of the new text took a
  reading test of ten tasks on a line driver. Both answered every task as the
  rules mean it, including four where the tempting spelling gives the opposite
  verdict: a tolerance in dB about a linear target, `relative` against `factor`,
  `greatest_to_least_ratio` against `amplitude_db` of a `peak_to_peak`, and
  `power_db` of a power gain. Neither would have guessed the names unprompted
  (`db20` and `db10`, `from_db`, `max_to_min_ratio`, `3 * geometric_sigma(x)`),
  and both read them right once read, so the names and `geometric_sigma(x) ** 3`
  stand. An error that names the right word is what leads a writer to it.
- **Step 1, `within` with `absolute`, `relative` and `factor`** (#405): the
  model's band of one keyword, the reader, the printer, the checker, the runner,
  the core and the view; `within_relative` and the tolerance by position gone,
  and the 46 calls and the tests' inline fixtures migrated. The rules of a
  limit's units are one crate, `bounds`, which the checker, planning and the
  core share: a band of a kind that its target takes, its domain held before it
  is formed, and a tolerance and a range's upper bound converted within their
  kind. A label is recorded in one unit by converting its records into the unit
  that the checker types its limit in where the report assembles them and again
  where shards merge, so that a merge is a whole run; each record carries that
  unit (`Measurement.typed_unit`), and a label typed in two units is refused.
  Unlike [What a report keeps](#what-a-report-keeps), the unit isn't decided of
  the whole test before anything simulates: a shard alone, and a key of
  `each(...)` that some conditions lack, keep their records' unit where they
  take one, even after a whole merge, as does a label whose surviving records a
  requirement's prefix leaves in one unit, so that the recorded unit can differ
  from the whole-test rule's; no verdict and no report's acceptance does, as a
  conversion keeps each record's verdict. A report keeps a file's unit but for a
  requirement of no dimension, which is read, and so recorded and given to a
  bench's bindings, in its field's declared unit, a field of `%` written `0.001`
  as `0.1 %`, so that a slope's product with it is what the checker types; a
  spec that wants another unit in its report states it with `to(...)`. No record
  of a checked-in block changes but for its typed unit, and nothing
  re-simulates.
- **Step 2, the four conversions** (#411): `amplitude_db`, `power_db`,
  `amplitude_ratio` and `power_ratio` in the quantity crate's evaluator, the
  checker, the runner and the verification view, each refusal naming the word
  that converts what it refuses. Zero's −∞ dB reaches a comparison as it stands;
  what orders takes it too, comparisons, `min`, `max`, `greatest` and `least`,
  and so do the two inverse conversions, which give 0. Every other operation
  refuses it, in a reduction's members and a statistic's arithmetic too, until
  step 4. The eight block specs that hold a gain and the four framework tests'
  copies of the low-pass convert through them: their reports are the same to the
  byte, and nothing re-simulates.
- **Step 3, a field declares its kind** (#403): a Quantity field's
  `(ledare.dimension)` states its kind with its dimension, a linear unit, `dB`,
  a level or a compound with a logarithmic part, and the loader refuses a unit
  of another kind wherever it reads one for a field: a requirements or
  parameters file, a variant, a BUILD or `.bzl` dict, a sweep's variants and
  axes, and a snippet; a PDK's descriptor and a verification's process gradients
  are checked where the build compiles them, and a measurement type's result
  states no level. The OTA's two `min_dc_gain` and the two preamplifiers'
  `min_gain` are fields of `dB`, which every file that states them already
  wrote, so no verdict or record changes.
- **Step 4, decibels and linear values never mix unasked** (#421): the quantity
  crate's conversion takes dB to and from no linear unit, so that the
  evaluator's `to()`, the checker's comparisons, collections and bench values,
  the runner and the core refuse a mix at one place; the evaluator composes
  values in dB and levels by ratio alone, a level by its three operations, and
  no arithmetic of a compound logarithmic unit; −∞ composes as zero. `mean`,
  `sigma` and the sensitivities refuse samples in dB and levels, `sum` and
  `peak_to_peak` values in dB and levels, in one wording that the checker, the
  runner and the core share (`bounds`); the Python statistics lose `unit`, and
  the core's guard on a spread of levels goes. The view ranks a margin in dB by
  a level's power degree or a conversion's name, and an axis swept in dB is read
  in dB. A figure still draws a type's gain on its own axis in dB, at its unit's
  power degree (`quantity::plotted`), which no spec reaches. Every report that
  builds, 743 of the 744 (the other is a layout meant not to draw), is the same
  to the byte, and no simulation's deck changes.
- **Step 5, like units cancel** (#426): the quantity crate forms no ratio, so
  that a quotient of like units is of no dimension, `V*(V/V)` is `V`'s and `sq`
  is a number (`unit.rs`). A unit keeps its text, which two rules of
  presentation alone read: a table writes a value of no dimension as recorded,
  as a prefix would read as another unit, and a type's figure draws a gain on
  its axis in dB at the power degree of what its unit is written as a ratio of
  (`quantity::plotted`), as before. The conversions take any value of no
  dimension, a field of `V/V` takes any unit of one, read in its declared unit,
  and a statistic still tells a bare number from a quantity in `1` by the
  expression's tree; a statistic of samples in `V/V` is in their normative unit,
  `1`, which a record states in its limit's unit. A refusal of a value in dB
  against a value of no dimension names both a limit in dB and the conversions,
  as a number and a ratio are one. The three amplifiers' specs drop
  `/ q("1 F/F")`; the current mirror's and the voltage divider's targets keep
  their units, and the fully differential OTA's bench keeps its products and
  quotients by `q("1 V/V")`, which a rewrite would re-run the simulations of.
  Every report that builds, 748 of the 749 (the other is the layout meant not to
  draw), is the same to the byte as step 4's, and no simulation re-runs: the
  decks that the step compiles again are the same, so every simulation keeps its
  key.
- **Step 6, `greatest_to_least_ratio`** (#424): the spread by ratio beside
  `peak_to_peak` in the format's model, the reader, the printer, the checker,
  the runner, the report's records (`ReductionKind.GREATEST_TO_LEAST_RATIO`) and
  the verification view, its rules of members one module that the checker and
  the runner share (`spec_format::ratios`). Of linear members it is in the
  quotient of their unit by itself, `A/A` of currents until step 5. A member
  that it doesn't take is refused naming it, by its key or its point, one that
  is no number too, which `peak_to_peak` records. `docs/bench_format.md` has the
  table of the two columns but for the statistics' two rows, which step 7 adds.
  No checked-in spec computes a spread by ratio, none changes, and nothing
  re-simulates.
- **Step 7, `geometric_mean` and `geometric_sigma`** (#430): the statistics of
  the samples' logarithms in the core, the checker and the runner, past step 4's
  gate on samples in dB and levels, which refuses their kinds alike
  (`bounds::statistic_unit`); of levels against two references in the first's
  unit, as levels compose. Each is an estimate of a kind of its own, whose
  arithmetic is a list, a geometric sigma's power by a positive number, in the
  checker (spec_format's `estimates`) and the core (`Estimate::raised`), every
  other step refused in words that end with the list
  (`bounds::GEOMETRIC_TAKES`), the checker's before it types units. Samples
  spread or don't by their own logarithms about their mean, decided once when
  the statistic is computed (`Statistic.unspread`), and a statistic whose
  logarithms aren't finite is refused, as no number is a pass. A factor records
  no relative margin and holds no guideline, and a statistic and its record say
  that it is geometric (`Statistic.geometric`, `Sampled.geometric`). The
  verification view draws the samples on a logarithmic axis, or in steps of dB,
  with the factor either side of the geometric mean by ratio. Python's
  statistics compute neither; the extension gives both to the test that holds
  them to numpy and scipy. No checked-in spec uses them, no report changes, and
  nothing re-simulates.
- **Step 8, a statistic's arithmetic carries its units** (#435): the core's
  estimate and the format's analysis (`ledare/spec/estimates.rs`,
  `ledare/spec/format/estimates.rs`). A statistic's product and quotient with a
  quantity are in the product and the quotient of their units. Over a quantity
  of its own dimension a statistic is their ratio, in `1`, its divisor converted
  into its unit as before, so that a ratio's figures are the same to the bit.
  `to()` converts it, into no unit in dB, of a level or with a logarithmic part
  (`bounds::converted_unit`), and a number shifts one of no dimension converted
  into its unit; each refuses a statistic that isn't finite, and so does an
  expectation that takes one, so that a NaN never counts as a pass
  (`estimates::not_finite`). A spread refuses its negation and a negative number
  or quantity that scales, multiplies or divides it, naming `abs(...)`
  (`bounds::never_negated`): the checker where the expression shows it, through
  a derived value too, and the run where a figure's sign does. The estimate of a
  number is gone, with `stated` and the checker's demand for a `to()` after a
  division, and so are `Statistic.negated` and the guard that read it. The
  checker types a statistic's units as a quantity's, so it refuses a product or
  a quotient with a value in dB, a level or a temperature in `degC` in the
  quantity crate's words, and the core in its own. spec.py's `Estimate` follows
  the core as far as its tests need: no `negated` and no `stated`, `to` to
  convert, and a product with a quantity. The current mirror's spread and three
  framework tests' statistics, which stated a ratio's unit by hand, drop it. Its
  geometric statistics keep step 7's list, which each of its operations refuses
  first, and step 7's refusal of a statistic whose logarithms aren't finite and
  step 8's of one whose figures aren't are one rule. Every report that builds,
  748 of the 749 (the other is the layout meant not to draw), is the same to the
  byte as step 7's, and nothing re-simulates.
- **After the steps, one definition of a statistic's arithmetic** (#444): the
  checker and the core had decided a statistic's arithmetic apart, kept in step
  by tests alone, which gave five disagreements in this work.
  `bounds::arithmetic` now defines every operation once, its kind, unit,
  difference, refusal and the refusals' order, the samples' unit and mode, and a
  guideline's eligibility, and both call it, so the checker no longer types a
  statistic's units as a quantity's, as step 8 above says it did. A conformance
  test (`//ledare/spec/runner:runner_arithmetic_test`) runs every operation on
  every kind of operand through both and holds them to one answer. No report
  changes, and nothing re-simulates.

A spec is where a user has to trust Ledare most: a check that means something
other than what its writer believes can pass a design that fails on silicon.
This proposal holds a spec's arithmetic to one rule:

**What a spec's text computes doesn't depend on the unit that a value happens to
be written in. Where a number can mean two things, the word that uses it says
which.**

Today's rules break it in five places, described
[below](#what-goes-wrong-today): a requirements file can change what a spec
computes; a conversion between dB and a linear unit needs facts that no unit
carries; a ratio of like units is and isn't a number; a tolerance's kind hangs
on a suffix; and a statistic's division reads how its divisor is written. The
proposal fixes each where the meaning is known, and infers nothing.

## What goes wrong today

### A file's unit changes what a spec computes

A field of dimension `V/V` may be written in `V/V` or in `dB`, and the run
computes in the unit that the file states. Arithmetic on a value in dB means
something else than on the same quantity in `V/V`:

| Expression | Operands in `V/V` | The same operands in `dB` |
| -- | -- | -- |
| `a - b` | their difference | their ratio |
| `0.9 * x` | 90 % of the gain | the gain to the power 0.9 |
| `x + q("3 dB")` | refused | the gain times 1.41 |

So one spec has two meanings, chosen by a file that the spec doesn't show. A
runner test on main (15b29505a) confirmed it, of the OTA's requirement:

```python
at_least(gain.gain, 0.9 * r().min_dc_gain, label = "dc_gain")
```

With `min_dc_gain { value: 45.0 unit: "dB" }` the limit is 40.5 dB, 106 V/V.
With the same requirement written as 177.8 V/V it is 160 V/V. The checker
accepts both, as it types the field in `V/V`, and nothing warns.

### A conversion between dB and a linear unit needs two facts

- **A ratio of amplitudes or of powers.** 6 dB is 2 as a ratio of voltages and 4
  as a ratio of powers. Today the linear unit says which, `V/V` or `W/W`, which
  is why `V/V` can't be `1`.
- **A ratio or an amount.** A value in dB is always a ratio. A linear number is
  a ratio (a gain, an attenuation) or an amount (a tolerance, a ripple, a
  drift), and its unit doesn't say which. Converting an amount gives nonsense
  that still checks: a tolerance of 0.05 dB becomes the factor 1.0058, which as
  an absolute tolerance about a gain of 1 accepts gains from 0 to 2; a ripple of
  0.012 becomes −38 dB, which is under a limit of 0.1 dB, as any difference of
  gains up to 1.01 is.

The conversion is implicit today, at every comparison and in every collection,
so neither fact is stated anywhere.

### Guessing the meaning from the expression

#305 and #389 tried to tell which values in dB were differences that must not
convert as gains, from the shape of the expression that computes them. The
classification needed a rule for every construct (`min` and `max`, the
reductions, derived values, tables, Monte Carlo samples, the report's records),
once in the checker for every unit that a run could give and once in the runner
for the units that it does give. Two rounds of review each found paths that the
rules missed, and the rules refused specs that a designer writes: a gain less a
fixed loss, `to(gain, "dB") - q("6 dB")`, held to a limit in `V/V`. A dB value
that is a gain and one that is a change look alike because they are alike. The
guard asked a question that the language can't answer.

### A ratio of like units is and isn't a number

`V/V`, `A/A`, `W/W` and `1` are four dimensions, so that dB can read its factor
from them; `(V/V)/(V/V)` is `1`, so that a relative error is a number; and
`V*(V/V)` isn't `V`. Each rule has its reason and together they surprise. Every
spec that uses a computed ratio as a factor carries a workaround:

- `beta = Cf / (Cs + Cf) / q("1 F/F")` in the three amplifier specs and the
  fully differential OTA's bench, which then multiplies it by `q("1 V/V")`;
- `feedback / q("1 V/V") * output_level` in that bench;
- `target = q("1 A/A") * p().ratio` in the current mirror;
- `target_ratio = q("1 V/V") * target` in the voltage divider.

Both agents of the [spec reductions](spec_reductions.md) reading test wrote
`to(x * (a / b), "V")`, which is refused.

### A tolerance's kind hangs on a suffix

`within(value, target, tolerance)` and
`within_relative(value, target, fraction)` differ by a suffix, and about a
target that is a number their third arguments look alike. Leaving the suffix out
turns a relative tolerance of 2 % into an absolute one of 0.02. Today the
current mirror's check is saved from that by accident: its target is in `A/A`
and its tolerance in `1`, which don't match. A duty cycle's, both in `1`, has no
such protection.

### A statistic's division reads its divisor's spelling

A statistic of Monte Carlo samples has an arithmetic of its own, which carries
no units. Over a quantity of its own dimension it converts the divisor and gives
their ratio. Over one of another dimension it divides by the divisor's number as
it is written and clears its unit, which the spec then states by hand,
`to(..., "A")`, converting nothing (`Estimate::divided` and `stated`,
`ledare/spec/estimates.rs`):

```python
at_most(to(3 * sigma(drops.voltage) / r().sense_resistance, "A"), q("10 uA"), label = "current")
```

Where three sigma is 30 uV, a file that says `0.01 ohm` gives 3 mA, which fails
as it should, and one that says `10 mohm` gives 3 uA, which passes. A unit
stated by hand has the same fault alone: `to(3 * sigma(ratio) / target, "%")`
records a spread of 0.02 as 0.02 %. No checked-in spec divides a statistic by a
quantity of another dimension or states one in a scaled unit, so none is wrong
today.

## The model

Two values compare in one of two ways, by their difference or by their ratio.
Each way has its own words:

| What the spec says | By difference | By ratio |
| -- | -- | -- |
| Combine two values | `a + b` | `a * b` |
| How two values differ | `a - b` | `a / b` |
| Repeat n times | `n * a` | `a ** n` |
| Spread of several | `peak_to_peak(...)` | `greatest_to_least_ratio(...)` |
| A band about a target | `within(..., absolute = t)` | `within(..., factor = f)` |
| Centre of samples | `mean(...)` | `geometric_mean(...)` |
| Spread of samples | `sigma(...)` | `geometric_sigma(...)` |

`within(..., relative = r)` is a third band, by difference, whose width is a
fraction of its target. Comparisons, `greatest`, `least`, `min` and `max` only
order values, and are the same either way.

There are three kinds of value:

- **A linear value**, in `V`, `F`, `1`, `%`: it takes both columns.
- **A value in dB**, a ratio written as its logarithm: it takes the ratio column
  alone. `q("10 dB") * q("20 dB")` is 30 dB, two stages in cascade, and
  `r().min_dc_gain / q("3 dB")` is 3 dB under the requirement. Every word then
  means the same of a gain whether it is written in dB or as a number, which is
  the rule above.
- **A level**, in `dBV`, `dBm`: a magnitude against a fixed reference, written
  as its logarithm. Of the ratio column it takes three operations,
  `level * gain` and `level / gain`, each a level, and `level / level`, a gain
  in dB. A product of two levels and a power of one are refused:
  `q("0 dBm") ** 2` would be 0 dBm, and −60 dBW of the same power written as −30
  dBW. It converts to and from its linear unit, `to(q("-40 dBV"), "V")`, as its
  unit fixes the conversion.

The names in the two columns don't mirror each other. Names that did would be
strange ones, so the table above goes into the docs, and is what makes the pairs
findable.

## The rules

### Like units cancel

`V/V`, `A/A`, `W/W`, `F/F`, `m/m` and `1` are one dimension, as in SI: a ratio
of like units is a dimensionless quantity. It isn't the language's bare number,
one written or a numeric field's, which a statistic's arithmetic tells from a
quantity in `1` today and still does. So `sigma` of the voltage divider's ratio
of two voltages takes its samples as quantities, as today, and a conversion
below takes a number or a dimensionless quantity alike. A unit keeps the text
that it was written or computed in, so a gain's field, its limit and its report
still say `V/V`, and a reader sees what was divided. The text means nothing more
to a spec, as `%` means 0.01 and nothing more: no spec's computation or
acceptance infers amplitude or power from a unit's spelling. Only a figure's
placement on an axis in dB reads it, as a measurement type's plot draws a gain
in `V/V` at 20 log10 and one in `W/W` at 10 log10, and a type's figure has no
other word for which a gain is. Only the dimension changes: `V*(V/V)` is of
`V`'s, `Cf / (Cs + Cf)` multiplies a gain, and each workaround above is a
product or quotient by 1 that its spec may drop. The current mirror's and the
voltage divider's targets keep theirs, which states the unit that their reports
record, `A/A` and `V/V`.

`%` and `ppm` stay what they are, scales of `1`: `q("5 %")` is 0.05 wherever it
stands, and `1 %/mm` is `0.01/mm`.

### Decibels and linear values never mix unasked

- A value in dB and a linear value share no arithmetic, comparison, collection
  or reduction, and `to()` doesn't convert between them.
- Four functions convert, each naming what the unit no longer says:
  `amplitude_db(x)` and `power_db(x)` give dB of a number or a dimensionless
  quantity, at 20 log10 and 10 log10; `amplitude_ratio(g)` and `power_ratio(g)`
  give the dimensionless quantity of a value in dB. Zero converts to −∞ dB,
  which compares, so a response of no gain fails its check as it does today and
  stops no test; a negative value is refused. −∞ dB, and a level of no
  magnitude, compose as the zero that they are: times or over a finite value, or
  to a positive power, the result is −∞ still, and a quotient by one is a
  division by zero, refused as a linear one is, as is one to a power of zero or
  less. So a check of a gain over a dead reference's stops, where their dB
  subtracted would be +∞, over any floor. Nothing checks the choice against the
  argument, whose unit is a number's whatever its text.
- A number never scales a value in dB or a level. `0.9 * x` of a gain in dB has
  three readings, 0.9 of its dB, 90 % of an amplitude and 90 % of a power, so it
  is refused; `x / q("1 dB")` is the gain less 1 dB, and no longer a number.
- `+`, `-`, a negation, `abs`, `sum` and `peak_to_peak` refuse a value in dB or
  a level, each error saying what composes them instead.
- A level and a linear value of its dimension still meet in a comparison, a
  collection and `to()`, converted as today. Two levels of one dimension against
  different references, `dBm` and `dBW`, convert into the first's unit before
  they compose or compare.
- A compound unit with a logarithmic part, a slope as `dB/K` or `dB/%` or a
  density as `dB/Hz` or `dBm/Hz`, takes no arithmetic, and no arithmetic makes
  one: `gain / q("100 K")` of a gain in dB is refused, and so are
  `threshold_sensitivity` and `current_factor_sensitivity` of samples in dB,
  which would give one. A value in such a unit is written, compared with another
  in it and held to a limit or a range in it, and takes no `within`
  ([below](#a-band-about-a-target-says-its-kind)). `greatest`, `least`, `min`
  and `max`, which only order, take one; no statistic, sensitivity, `sum`,
  `peak_to_peak` or `greatest_to_least_ratio` does, as each computes a
  difference or a ratio. One against a reference, `dBm/Hz`, converts to and from
  its linear unit with `to()`, as a level does; one of a ratio, `dB/Hz`,
  converts to none. Today a slope's product depends on how its operand is
  spelled: `q("1 dB/%") * r().duty_delta` is 5 dB where the file says `5 %`, and
  a slope of 0.05 dB/% where it says `0.05`. No block uses such a unit, and
  arithmetic on one waits for a block that does.

### A band about a target says its kind

`within` takes exactly one of three keywords, and `within_relative` is gone:

```python
within(ratio, target, relative = r().max_ratio_error)   # target ± 2 % of it
within(vout, q("0.9 V"), absolute = q("5 mV"))          # target ± 5 mV
within(gain, q("100 V/V"), factor = 1.1)                # target / 1.1 to target * 1.1
```

About a target of 100, `relative = 0.1` accepts 90 to 110 and `factor = 1.1`
accepts 90.91 to 110: they are different contracts, and the docs show both. A
target in dB or a level takes `factor` alone, with a tolerance in dB,
`factor = q("0.05 dB")`, which is the band that "within 0.05 dB" means. The
target's kind decides, as the value is recorded in the target's unit: a level
about a linear target, `within(power.level, q("1 mW"), relative = 0.1)`,
converts to `mW` and takes any of the three, and a power in `W` about
`q("0 dBm")` takes `factor` in dB. A temperature in `degC` takes `absolute` in
`K`, as today, and neither `relative` nor `factor`, as a ratio of temperatures
in `degC` depends on where their zero is. A factor is finite and at least 1, or
0 dB. Its target is finite, and positive where it is linear: about
`amplitude_db(0)`, which is −∞ dB, both edges would be −∞, and a response of no
gain would pass. A band of any kind whose edge comes out infinite is refused.
`relative` is a fraction of its target's magnitude, as today, so a negative
target's band is as wide as a positive one's. An `absolute` tolerance and a
`relative` fraction are finite and not negative, held to that before the band is
formed: about a target of 0 V a fraction of −10 % would give the band that 10 %
does.

A compound unit with a logarithmic part takes no `within`, as a value or as a
target. A noise density in `dBm/Hz` is held within 1 dB and a gain's drift in
`dB/K` within 0.001 dB/K, and `dB/Hz` may be either, a density or a filter's
slope, so the unit names no tolerance. `between`, with two written bounds, holds
one. Today a tolerance in `dB` is accepted about a target in `dB/Hz`.

A tolerance and a range's bounds are in any units of their kind that convert
into each other, which two compound logarithmic units of different scales,
`dB/Hz` and `dB/kHz`, don't. `absolute`'s tolerance converts into the unit of
its target's differences, `q("5 mV")` about a target in `V`, and `between`'s
upper bound into its lower bound's unit, in which the measurement is recorded.
Today both are refused unless their texts are the same, which lets a file's
spelling decide whether a spec runs ([below](#a-field-declares-its-kind)). Two
spellings of one band are the same band but for floating-point rounding: a value
within a rounding of an edge may fall either side of it, as it may by any
conversion today.

`factor` is also where a converted tolerance belongs. A tolerance that a
requirement states in dB, about a linear target, is
`factor = amplitude_ratio(r().tolerance)`, which is right, where no linear
tolerance of today's means the same.

### A spread by ratio

`greatest_to_least_ratio(...)` is the greatest over the least, where
`peak_to_peak(...)` is the greatest less the least. It takes `peak_to_peak`'s
operands, across a collection or over a test's conditions with `over` and `per`,
records the two members that set it as `peak_to_peak` does, and gives a
dimensionless quantity of linear values and a value in dB of values in dB or of
levels.

- Over conditions it is an expectation's or a derived value's whole value, as
  every such reduction is, so a conversion goes inside it:
  `greatest_to_least_ratio(amplitude_db(gain), over = "temperature")`.
- Its linear members are positive and finite, and its members in dB and its
  levels finite, as no power is −∞ dBm. A temperature in `degC` is no member.
  One that isn't allowed is refused, naming it: of supply currents of −2 mA and
  −1 mA the greatest over the least is 0.5, which would pass any limit above 1.
  A writer who means their magnitudes writes `abs(...)`.
- Its members are of one kind. A collection that mixes a level with linear
  values, which the other reductions convert into its first member's unit, is
  refused, as the first member would choose between a quantity and dB.

### Statistics by ratio

`mean` and `sigma` keep one meaning, the arithmetic mean and the standard
deviation. They are the difference column's, so they refuse samples in dB, as a
spec's do today, and levels, of which a spec's `mean` today is the mean of their
linear values, the powers in `W` of samples in `dBm`. A writer who means that
writes `mean(to(x, "W"))`, and one who means the mean of the figures in dBm
writes `geometric_mean(x)`. The Python statistics, which take samples in dB with
`unit = "dB"`, lose that. `geometric_mean` and `geometric_sigma` are the mean
and the standard deviation of the samples' logarithms:

- `geometric_mean` is in its samples' unit: of 1 V and 4 V it is 2 V, and 2000
  mV of the same samples in mV. Of samples in dB or of levels it is the mean of
  their values in dB, in their unit.
- `geometric_sigma` is a factor, a number of at least 1 of linear samples and a
  value in dB of samples in dB or of levels. Its report must never give it its
  samples' unit.
- Linear samples are positive and finite, samples in dB and levels finite, all
  of one kind, and none a temperature in `degC`. One that isn't allowed is
  refused, naming it.
- Their bounds are `mean`'s and `sigma`'s of the logarithms, exact where the
  logarithms are normally distributed, the assumption that `sigma` states, on
  the logarithmic scale. Samples that don't spread are refused, as `sigma`'s
  are, by a test of their logarithms about their mean, before any figure is
  converted, so that it is the same of a factor near 1, of a value near 0 dB and
  of levels against any reference.
- A geometric statistic takes one piece of arithmetic: `geometric_sigma(x) ** n`
  of a positive number, `** 3` three sigma, its bounds raised alike. A
  statistic's arithmetic is a list of what it takes, in the checker and in the
  core, and everything else is refused with what the list holds. So
  `3 * geometric_sigma(x)` is refused, and so is a product or a quotient with a
  value in dB, which the ratio column would give a value: a spread of 2 dB over
  `q("3 dB")` would be one of −1 dB, under any limit. A negative exponent would
  make every spread a factor under 1, and 0 would leave none. `geometric_mean`
  takes no arithmetic, `abs` or `to()` until a block needs one, and is recorded
  in its limit's unit as any value is. A derived value that names a geometric
  statistic is one, with its list. Two statistics still don't combine, so
  `geometric_mean(x) * geometric_sigma(x) ** 3` explains the factor and isn't a
  spec's value.
- A factor records no relative margin, as a level doesn't, since a factor of 1
  is no spread.
- A geometric spread holds no guideline (`holds`), which takes `sigma`'s, until
  a block needs one. Refusing it can be loosened once sign-off's reading of a
  factor is settled.

### A statistic's arithmetic carries its units

`mean` and `sigma` keep the arithmetic that they have today but for a quantity's
part in it:

- A statistic over a quantity is in the quotient of their units, its estimate
  and its bounds divided as a quantity is. The sense resistor's spread
  [above](#a-statistics-division-reads-its-divisors-spelling) is the same
  current whether its file says `0.01 ohm` or `10 mohm`. Over a quantity of its
  own dimension it is their ratio, a dimensionless quantity.
- A statistic times a quantity is in the product of their units alike. Today it
  is refused, as no arithmetic carried a unit.
- `to(statistic, "unit")` converts it as it converts a quantity, 0.02 to 2 %,
  and refuses a unit of another dimension. Nothing states a unit by hand, so an
  expectation's value needs no `to()`, and the estimate of a number, which was a
  statistic that waited for one, is gone. A number shifts a dimensionless
  statistic, where today it shifts an estimate of a number, and it shifts as the
  quantity that it is in `1`, converted into the statistic's unit:
  `to(mean(gains.gain) / target, "%") - 1` is the mean's relative error, the
  ratio less 100 %. Added to the figure as it stands, the 1 would take 1 % off,
  and a scale written `50 %` or `0.5` would decide what a number adds.
- What divides nothing today still doesn't. A mean of temperatures in `degC`
  takes neither a product nor a quotient: it shifts by a difference in `K`, and
  less another temperature it is a difference in `K`, as today. Their `sigma` is
  in `K`, a linear statistic like any other. A statistic takes neither a product
  nor a quotient with a level, a value in dB or a temperature in `degC`, and
  nothing divides by a statistic.
- A spread is never negated. `sigma(currents.id) / nominal.id` of a branch
  current of −1 mA and a spread of 50 uA is −5 %, which is under any upper
  limit: today `at_most` passes it against 1 %, and only `holds` refuses a
  negated spread (`recording.rs`). A negative number or quantity that scales,
  multiplies or divides a spread is refused, and so is a spread's negation, with
  an error that names `abs(nominal.id)`. Refusing the operation closes every way
  to a limit at once, where a rule of `at_most` alone would leave a range's
  upper bound, a member of `worst(...)` and a shift, which forgets a spread's
  sign today. A quantity's sign is a run's, so that refusal is the run's. What
  is lost is `at_least` of a spread negated on purpose, which no spec writes,
  and it can be given back.

No checked-in spec's value changes: each divides by a quantity of the
statistic's own dimension, which today converts too.

### A field declares its kind

A field's `(ledare.dimension)` states its kind with its dimension: a linear
unit, `dB`, a level, as `dBm`, or a compound with a logarithmic part, as `dB/K`.
A requirements or parameters file, a variant, a sweep and an axis's values write
a unit of that kind, and the loader refuses another when it reads them. So the
checker knows the kind of every name before anything is simulated, and every
rule above that is of kinds is checked then. What is of a value, that a member
is positive or finite, is checked when the run has it. Within a kind a file
still chooses its unit, `mV` for `V`, which changes no meaning and, with the
units of a band [above](#a-band-about-a-target-says-its-kind), no spec's checks:
the buck stage's `between(switching.undershoot, q("0 V"), r().max_undershoot)`
holds whether its requirement says `1 V` or `1000 mV`.

Four fields are declared in `dB`: the OTA's two `min_dc_gain`, which six
requirements files write in dB, and the preamp's and the resistor preamp's
`min_gain`, which their BUILD files take as 10 dB from the SAR ADC's
requirements (`blocks/cdac/requirements/sar_adc.bzl`). No other block's file
writes a field in a logarithmic unit.

## Worked examples

**An amplifier's gain.** Eight block specs hold a gain in `V/V` to a limit in
dB. The three amplifiers compute theirs, shown as the Miller OTA's:

```python
# today
beta = r().feedback_capacitance / (r().sampling_capacitance + r().feedback_capacitance) / q("1 F/F")
min_dc_gain = to(q("1 V/V") * (0.5 / (accuracy * beta)), "dB")
at_least(open_loop.dc_gain, min_dc_gain, label = "dc_gain")

# proposed
beta = r().feedback_capacitance / (r().sampling_capacitance + r().feedback_capacitance)
min_dc_gain = amplitude_db(0.5 / (accuracy * beta))
at_least(amplitude_db(open_loop.dc_gain), min_dc_gain, label = "dc_gain")
```

Its report records the gain in dB against 54.2 dB, as today; the fully
differential OTA's limit is `1 / (accuracy * beta)`, 60.2 dB. The OTA's two
specs and the two preamps hold theirs to a requirement in dB, whose field says
so:

```python
at_least(amplitude_db(dc_gain.dc_gain), r().min_dc_gain, label = "dc_gain")   # the OTA
at_least(amplitude_db(response.gain), r().min_gain, label = "gain")           # the preamps
```

**The low-pass filter's passband.**

```python
# today
within(response.gain, q("0 dB"), q("0.05 dB"), label = "passband_gain")

# proposed
within(amplitude_db(response.gain), q("0 dB"), factor = q("0.05 dB"), label = "passband_gain")
```

A response of no gain converts to −∞ dB and fails the check, as today.

**A gain's variation over temperature.** With a gain from 10.000 to 10.012 and a
limit of 0.1 dB:

```python
at_most(
    greatest_to_least_ratio(
        amplitude_db(open_loop.dc_gain),
        over = "temperature",
        per = ["corner", "supply"],
    ),
    q("0.1 dB"),
    label = "gain_variation",
)
```

It records 0.0104 dB, and the two temperatures that set it. The mistaken
spelling, `amplitude_db` of a derived `peak_to_peak` of the gain, would record
−38.4 dB and pass any difference of gains up to 1.01, about eight times the
limit at a gain of 10; see [what remains](#what-remains).

**A gain's spread over mismatch.**

```python
at_most(geometric_sigma(amplitude_db(gains.gain)) ** 3, q("0.3 dB"), label = "gain_3sigma")
```

**The confirmed bug.** `0.9 * r().min_dc_gain` is refused when the spec is
checked, as the field is in dB. Its writer states one of the two meanings:
`r().min_dc_gain ** 0.9`, which is 0.9 of its dB, or
`amplitude_db(0.9 * amplitude_ratio(r().min_dc_gain))`, which is 90 % of the
gain. A requirements file can no longer choose between them.

## What a report keeps

A measurement is recorded in its limit's unit, as today, a range's in its lower
bound's, and a `within` of any kind is recorded as the range that it accepts,
which `Limit.between` holds. A margin against a limit in dB stays a difference
of the two figures in dB.

A file's unit is kept, as today, with one exception: a requirement of no
dimension is read, and so recorded and given to a bench's bindings, in its
field's declared unit, so a field of `%` that a file writes as `0.001` reads as
`0.1 %`. A number scales a slope and a fraction cancels its denominator, so
`q("10 dB/%") * r().fraction_pct` would otherwise be 1 dB or a slope of 0.01
dB/% by the file's spelling alone. A spec that wants a particular unit in its
report states it with `to(...)`. Step 5 extends this to the spellings of like
units, as `mV/V` given to a field of `V/V`.

A label is recorded in one unit. Where every limit that it is held to is in one
unit, at every condition of its test and in every expectation that states it,
that is its unit, as today. Where they differ within a kind, as an axis written
`500 mV` and `1 V` gives, it is the unit that the checker types the limit in, a
field's declared unit or the unit of an axis's first written value, and each
value and bound converts into it. Today the report refuses a label that two
conditions record in two units. Two expectations may share a label, as today,
where the checker types their limits in one unit, and are refused where it
doesn't, however a file spells them: the typing is the spec's own text, so no
file decides whether a report is accepted. The checker refuses them where it
knows the labels. Where only a run's results show that two share one, as a key
of `each(...)` that a measurement names beside a label written out, the report
does, where it assembles the label's records. A record carries the unit that the
checker types its limit in, so that a merge of shards, each of which may hold
one of the two, decides as a whole run does. A limit's unit depends on no
simulation's result and is read of the whole test, so every shard finds the same
unit whatever part it runs, and a key of `each(...)` that some conditions lack
has its label's unit as the rest do. The new records are a statistic's, which
says that it is geometric, and `greatest_to_least_ratio`'s, a reduction of its
own kind beside `peak_to_peak`'s.

The results view shows a margin in dB as a percentage too, and ranks lines by
it, converting it as the field's ratio (`tightness`,
`ledare/view/spec/results.rs`), an amplitude's where the field doesn't say. A
margin against a level, as in `dBm`, or a level's density, as in `dBm/Hz`, keeps
both, by its linear unit's power degree: 3 dB of a power is 99.5 %. Today the
view takes a density's for an amplitude's (`ratio_of`), which the step corrects.
A margin in dB alone is shown in dB with no percentage, and ranked as an
amplitude's, which orders lines and changes no verdict.

A geometric statistic's samples are drawn on a logarithmic axis, those in dB or
of levels in equal steps of dB, with its mean and, about it, its factor as a
band by ratio. The view's arithmetic moments and its intervals by difference
stay `mean`'s and `sigma`'s.

## What it gives up

- **The unit that chose 20 log10 or 10 log10.** [The units proposal](units.md)
  rejected two conversions, as the writer of a limit would choose and a voltage
  gain of 100 would pass a limit of 20 dB of power. Here the writer of the
  conversion chooses, at the value that it converts, so the choice stands beside
  the figure's name, where a review reads it. Nothing checks it: `power_db` of a
  voltage gain gives half its dB.
- **A current's ratio told from a voltage's.** A ratio in `A/A` held to a limit
  in `V/V` is accepted, as in SI. No case is known where the check found a
  mistake.
- **A sheet resistance told from a resistance.** `sq` is a number, so `ohm/sq`
  is of `ohm`'s dimension. A sheet resistance times a count of squares is in
  `ohm` as today; one compared with a resistance is no longer refused. Sheet
  resistances are the PDK's descriptor's, which Ledare's code reads.
- **`10 dB + 20 dB`.** It is how an engineer writes a cascade, and it is
  refused, with an error that says to write `*`. With `+`, a writer who takes
  two linear figures for values in dB and holds their sum to a requirement gets
  a linear sum and no error; `stage1.gain * stage2.gain` is the cascade either
  way. Refusing `+` of values in dB costs an error and gives no wrong result.
  That writer's linear sum remains, as `+` of linear values must, and the habit
  of `*` is what avoids it.

### What remains

`amplitude_db` of an amount, a difference or a `peak_to_peak`, and
`amplitude_ratio` of a tolerance used as `absolute` or `relative`, can still be
written, and give the nonsense of
[above](#a-conversion-between-db-and-a-linear-unit-needs-two-facts). Nothing in
a value tells a ratio from an amount, and a rule that guessed would be #389's
again. What changes is that each has one meaning, visible in the spec's text and
independent of any file, and that the right spelling has a word:
`greatest_to_least_ratio` for a spread, `factor` for a band. An error about a
tolerance of the wrong kind says to convert the value, not the tolerance. It is
a mistake that a review can see, where today's is one that a review can't.

A voltage in `V` doesn't say whether it is RMS, a peak or DC, so a peak held to
an RMS limit is wrong in `V` and in `dBV` alike. That is no worse here and isn't
addressed.

## Where the code stands

Read on main at fd824c4d6; nothing was run but the test of the confirmed bug.

- **The quantities' crate** (`ledare/quantity`): a ratio is a dimension of its
  own (`unit.rs`), `kind`, `difference_unit`, `power_degree` and
  `unspecified_ratio_level` describe levels (`quantity.rs`), and the evaluator
  types arithmetic by five classes, linear, level, absolute, difference and
  slope, with `to(...)` a node of its tree and `abs`, `exp`, `ln`, `log10`,
  `max`, `min` and `sqrt` its functions (`evaluator.rs`). Python reaches the
  same crate (`quantity.py`), so it follows.
- **The expectation core** (`ledare/spec`): `recording.rs` holds `within`'s and
  `within_relative`'s units (`check_within_units`,
  `check_within_relative_target_unit`), requires a range's bounds in one unit's
  text (`check_between_units`), and refuses a spread of levels held to another
  unit than dB; `statistics.rs` has `sigma` and `mean`, and `estimates.rs` an
  estimate's arithmetic. The Python statistics take `unit = "dB"` (`spec.py`),
  which only tests use.
- **The format and the runner**: the checker types units and refuses what it
  knows of them before a run (`ledare/spec/format/check.rs`, the runner's
  `limit_units.rs`), an estimate's steps are `ledare/spec/format/estimates.rs`,
  and the runner evaluates in `ledare/spec/runner/evaluation.rs`.
- **The specs**: 29 `within(...)` in 19 specs and benches and 17
  `within_relative(...)` in 14, beside the fixtures that the parser's, the
  runner's and the view's tests write inline; dB in eight block specs, the three
  amplifiers' computed limit, the OTA's two and the two preamps' against a
  requirement in dB, and the low-pass filter's passband, with the four framework
  tests' specs that copy it; the workarounds
  [above](#a-ratio-of-like-units-is-and-isnt-a-number). No spec or bench
  computes with a value in dB.
- **Measurement types** return gains in `V/V` and compute the dB of their plots
  themselves, so none changes.

## Steps

The work lands as several changes for review, in an order that keeps every test
passing. Nothing downstream sees a state between them, so no step needs to
protect a user of the one before. A word that is renamed or removed is simply
gone.

0. **A reading test** of the new words, as the spec reductions' was: agents
   write and predict checks from the docs' draft of the table and the rules. It
   may rename `greatest_to_least_ratio`, the four conversions and `factor`
   ([open questions](#open-questions)).
1. **`within` with `absolute`, `relative` and `factor`.** The model, the reader,
   the checker, the printer, the runner and the core; `within_relative` and the
   positional tolerance gone; the 46 calls and the tests' inline fixtures.
   `factor` about a level takes today's tolerance in dB, and the low-pass
   filter's band, a gain in `V/V` about a target in dB, still converts as today
   until step 2 moves it and step 4 refuses it. A tolerance and a range's bounds
   in any units of their kind, converted alike where the checker previews a
   limit and where the runner records it, a label recorded in one unit
   ([above](#what-a-report-keeps)), and no `within` about a compound logarithmic
   unit, whose test in the runner's (`report_tests.rs`) becomes a refusal's.
2. **The four conversions,** added. Until step 5 they take a ratio's unit, as
   `V/V`, as they will a dimensionless quantity's. The eight block specs and the
   four framework tests' convert through them, with the test of a response of no
   gain, which fails its check and stops nothing.
3. **A field declares its kind.** The loader's check, wherever a file, a
   variant, a sweep, a BUILD file or an axis states a quantity; the OTA's two
   `min_dc_gain` and the two preamps' `min_gain` in `dB`. Its test is that a
   file which writes a field's other kind is refused, so that none chooses what
   an expression of the field computes.
4. **Decibels and linear values never mix unasked.** The evaluator's rules for a
   value in dB and a level, `to()`, comparisons, collections and reductions;
   `mean` and `sigma` of samples in dB or of levels, and the sensitivities; the
   Python statistics' `unit`, whose tests of statistics in dB
   (`statistics_test.py`, `statistics_scipy_test.py`) become the refusal's; no
   arithmetic of a compound logarithmic unit, nor of a level but its three
   operations; the view's percentage of a margin in dB. The confirmed bug's
   `0.9 * r().min_dc_gain` is refused here. The core's guard on a spread of
   levels goes with what it guarded.
5. **Like units cancel.** The dimension; the specs' workarounds dropped, but for
   the current mirror's and the voltage divider's targets, which state their
   reports' units, so that no record changes its unit and the mirror's statistic
   divides by a quantity as today; `sq`. It needs step 4, without which
   `to(x, "dB")` of a dimensionless quantity would have no factor. A statistic's
   arithmetic still tells a bare number from a quantity in `1`, and the voltage
   divider's spread of a ratio of voltages, which holds `RESISTOR_SIZE`, records
   what it does today.
6. **`greatest_to_least_ratio`,** beside `peak_to_peak` in the format, the
   runner, the report and the view, with what it refuses of its members.
7. **`geometric_mean` and `geometric_sigma`,** with the statistic's kind and its
   list of arithmetic in the checker and the core, which step 8 keeps as it
   widens `mean`'s and `sigma`'s, the test of spread on the logarithms, a way
   past the gate that refuses samples in dB before a statistic is chosen
   (`evaluation.rs`), their records, and the view's axis and words for them.
   Checked end to end: the verdict, the bounds, the report and the view agree on
   what the figure is.
8. **A statistic's arithmetic carries its units.** The core's estimate and the
   format's steps (`ledare/spec/estimates.rs`,
   `ledare/spec/format/estimates.rs`): a quotient and a product with a quantity
   in their units, `to()` converting, a number's shift converted, the estimate
   of a number gone, and a spread refusing a negative factor and a negation, its
   flag for one gone. The specs that state a ratio's unit by hand, as
   `to(..., "Hz/Hz")`, keep it as a conversion or drop it. Its tests are the
   sense resistor's, one current of two spellings, a number's shift of a
   statistic in `%`, and the spread over a negative current. It needs step 5, so
   that a spread in `V` over a gain is in `V`, and no other.

Each step revises `docs/bench_format.md`, `docs/measurement_types.md` where it
states a unit's rules, and the decisions
[below](#what-it-changes-of-the-decisions). No step changes a verdict. Steps 1
to 4 change the text of the specs that they touch; step 5 keeps the unit that
each judgment is recorded in, by the two targets that it keeps, and how a
statistic's samples are presented is for the step's review to check.

## What it changes of the decisions

In [decisions/specs.md](../../internal/decisions/specs.md), each by its first
words:

- "Two units are of one dimension where a value converts from one to the other;
  a quotient of two units of one dimension is a ratio of it, ...", "A square,
  `sq`, is the ratio of two lengths, ..." and "A ratio of two quantities of one
  dimension is stated in that ratio's unit, ...": like units cancel (5).
- "Arithmetic on quantities follows its operands' kinds, as an `Estimate`'s
  does, ..." and "The crate evaluates expressions of quantities from a tree
  ...": the three kinds, the ratio column and the conversions (2, 4).
- "What the proposal leaves open of levels: a level over a unit of `Hz`'s ...":
  no arithmetic of a slope or a density, and zero's −∞ through a named
  conversion (2, 4).
- "A measurement's figures reach the core as quantities (`ledare.Quantity`),
  each ...", which refuses a range in two units, a tolerance in another unit
  than its target's differences' and a label recorded in two: each converts
  within its kind (1).
- "Every Quantity field of every proto states its dimension, ...": and its kind
  (3).
- "A computed value is in the unit that its operators give, ...", which has a
  requirement read alone keep its file's unit, `dB` of a field in `V/V`: the
  field's kind (3).
- "A margin is the signed distance from the value to the bound that applies,
  ...": a factor records no relative margin (7).
- "A statistic is of quantities, of their values in one unit, ...", "A statistic
  of samples that don't spread is refused." and "An expression of a Monte Carlo
  statistic is the estimate's arithmetic, ...": no `mean` or `sigma` of levels
  (4) and the geometric statistics (7). The last also changes for a quotient's
  units (8): it rejected `to(...)` of an estimate converting it, as a statistic
  over a quantity had no unit to convert from, and now it has one. A spread
  takes no negative factor and no negation there.
- The entries of [Expectations](../../internal/decisions/specs.md#expectations)
  that state `within`'s and `within_relative`'s units, and "The checker checks a
  bench and a spec that reads it against the descriptors ...", which holds a
  range's bounds and a tolerance to one unit's text (1).
- "A reduction over a test's conditions is `greatest(...)`, `least(...)` or
  ...", "A reduction over a test's conditions is held at each group ..." and the
  entries that list a collection's reductions: one more (6).
- "A spec check's results are shown by `<block>_<pdk>_verification_view`, ...":
  a margin in dB without a percentage (4), and a geometric statistic's axis (7).
- The decision that #389 would have added isn't.

## Open questions

1. **The names.** Settled by step 0: the names stand, read right by both agents
   once read. `greatest_to_least_ratio` is long and says what it is. The shorter
   `spread_factor` uses "spread", which the docs keep for what `sigma` measures,
   so it could be read as the geometric sigma. `amplitude_db`, `power_db`,
   `amplitude_ratio` and `power_ratio` state in words the one choice that a
   conversion can get silently wrong, where `db20` and `db10`, which designers
   know from other tools, leave the reader to recall which is the power's and
   have no usual name for the inverse. The other mistakes of a name are refused:
   a value in dB given to `amplitude_db`, a number to `amplitude_ratio`. They
   stand unless the reading test finds them misread.
2. **`geometric_sigma(x) ** 3`.** Settled by step 0: it stands. It follows from
   the rules and is the least natural spelling in the table, as an engineer says
   "three sigma is 0.3 dB". `3 * geometric_sigma(x)` is refused with the
   spelling that works, so it costs an error and no wrong result, and the usual
   check of a mismatch is `3 * sigma(x) / target` of linear values. A keyword,
   `geometric_sigma(x, sigmas = 3)`, is the alternative if the reading test
   finds writers stumbling.

No question is open.

## Not proposed

- **A guard that classifies expressions** (#305, #389):
  [above](#guessing-the-meaning-from-the-expression).
- **`+` and `-` among values in dB.** Safe against a file's unit once nothing
  mixes unasked, and familiar; [what it gives up](#what-it-gives-up) says why
  `*` and `/` are chosen.
- **No arithmetic on values in dB at all.** A margin under a requirement in dB
  would convert out and back, choosing amplitude or power where neither matters.
- **No conversion in a spec, a measurement giving each figure in dB.** A limit
  that a spec computes, as the amplifiers', would be held and reported as 513
  V/V where its designer reads 54.2 dB, and each figure missing in dB would be a
  change to a measurement type.
- **`V/V` kept apart from `1` to tell a signal's ratio from a relative amount.**
  It does protect a `within` that lost its suffix, by a rule that no engineer
  reads that meaning into. The keyword states it.
- **A conversion checked against its argument's unit,** `power_db` refusing a
  value written in `V/V`. `V/V` is a spelling of 1, as `%` is of 0.01, and a
  rule that read a unit's text would keep `V/V` apart from `1` by another door.
  It would also hold only where a value's text survives its arithmetic.
- **`%` dropped, or adding only to `%`.** `%` is a prefix. `gain + q("10 %")`
  adds 0.1, as `gain + 0.1` does, and a rule against one would leave the other.
- **A file's value converted to its field's unit when it is read.** A tolerance
  of 0.05 dB in a field in `V/V` would become 1.0058.
- **A level accepted for a linear field and converted when it is read,** as −10
  dBm for a field in `W`. The conversion is exact, so it would be safe, but a
  report's limit would no longer be the figure that its file states. The strict
  rule can be loosened to this later, where this one couldn't be tightened.
- **A field or a figure that declares itself a gain,** so that `to()` converts
  it. One more thing to declare, for one case.
- **Amounts and ratios as types.** Linear arithmetic makes both of the same
  numbers, so every operator would need a rule: the machinery of #389.
- **A rule for a slope's arithmetic,** a bare number scaling it and a quantity
  of its denominator's dimension applying it. It would close the hole that
  today's has, for units that no block states.
- **A band computed in a unit of its own,** so that a target's spelling couldn't
  move a value at its edge by a rounding. A simulated value doesn't stand on an
  edge to its last bit, and every conversion rounds alike.
- **`mean` and `sigma` of levels as of their linear values,** as today. Both are
  the difference column's, which a level takes none of, and the mean power is
  one `to()` away.
- **`within` about a slope or a density,** with a rule that told the two apart.
  No block states one, and `between` holds it.
- **`mean` of samples in dB as their geometric mean,** told by where the
  conversion is written. One name would have two meanings.
