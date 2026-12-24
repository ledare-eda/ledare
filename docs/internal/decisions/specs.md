<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Ledare design decisions: specs

Whether a block has a spec, which of its simulations a target leaves out, and
which tests a reading's marks run alone, how its bench holds its fixtures,
preparations and readers apart, what a measurement type is and how its program
is called, the format of benches and specs as data files, how its tests receive
their measurements, where a spec's conditions and limits live (a use's
requirements), what a spec bounds (area, power, delay, offsets under gradients
across the die), how it and a test check a statistic of Monte Carlo samples, the
hooks that checks read (its DC states and activities), sweeps, and quantities
and their units. How measurements run is in
[netlists_and_simulation.md](netlists_and_simulation.md).

[Before changing Ledare](../../../AGENTS.md#before-changing-ledare) explains how
to select entries and follow references.

## A block without a spec

**A block may lack a spec; then nothing may use it, as nothing can judge it.** A
block's spec is optional (`ledare_block`'s `verification`), so that a block can
be written, drawn and checked before it has one. A block without one has the
checks that need no spec: its children, layout, DRC, LVS, extraction, symmetry,
matching and golden tests, and its purity test; it has no spec checks, before or
after layout, no requirements and no sweep. Nothing may use it: its `name` fails
to build, saying that it has no spec, as for an unfinished block, and so does
its `name_<pdk>_gds`; its `name_library` is visible only to its package, scratch
code and framework_tests, and a variant or a parent that names that fails to
build too. `dac_comparator` is one, without a spec yet of what the DAC and the
comparator do together, which a comment in its BUILD file says. A block with a
spec is finished unless what it lists marks it unfinished (signoff.md, "A block
that lists what a foundry or its use rejects is unfinished, ..."). The cost is
that a demo block without a spec passes `bazel test //...`. *Rejected:* an empty
spec class for such a block (a spec that claims nothing, and that a runner would
have to accept for every block); `work_in_progress = "<why>"`, as it was (a
status where the fact decides, and its case with a spec, which no block used, is
what a listed shortfall of `postlayout` covers); `has_spec = False` (the same
fact twice in one call); a required `verification` argument, written
`verification = None` where there is none (the restriction already surfaces an
accidental omission, at the first use).

## Simulations that a target leaves out

**A target may leave its spec's tests of Monte Carlo samples and under the
gradients unsimulated, each kind with why, which its spec checks then neither
plan nor run, and its tables rate Unchecked; it is then unfinished.**
`unsimulated = {"monte_carlo": "why", "gradients": "why"}`, on `ledare_block`
and `ledare_variant`, the target's own, the same on every process, names the
kinds that the runner leaves out: every test that declares a measurement of a
`monte_carlo(...)` population or `gradients(...)`, before layout and after it.
The BUILD file fails to load on a key that isn't one of the two (`UNSIMULATED`
in ledare/listing.bzl), a blank reason, a reason with a line break, and a target
without a spec; the checks' planning fails, naming the kind, where the spec has
no test of it, or where leaving it out leaves no test, so a kind can't outlive
its tests (a reason can go stale, as one that a change of the target's sizes
makes false). The kinds reach the actions, which they change: `LedareBlockInfo`
carries the dict, and the checks' rules (simulation.bzl, report.bzl) give the
planning and the reports `--unsimulated=<kind>`, the key alone, only where the
target names one, so no other target's command line changes. The reasons reach
the sign-off and qualification tables, the sign-off view's manual data action
(`name_<pdk>_signoff_data`), and the bench and verification views
(`name_<pdk>_bench_view`, `name_<pdk>_prelayout_verification_view`,
`name_<pdk>_verification_view`) alone, as `unchecked`'s reach its tests, so an
edit of one reruns no check's action. The sign-off table's Spec line is
Unchecked, as the target leaves part of its spec unchecked and could change that
("A line of the sign-off table is rated OK, Not OK, Not followed, Unchecked or
Unsupported, ...", signoff.md), but Not OK where the target lists a shortfall
after layout too, and says which tests aren't simulated, why, and that this
marks the target unfinished; the qualification table says so below its rows, as
the tests left out have none. The reports don't name the tests left out: a field
of `SpecReport` would change spec_report.proto, which every spec check's program
imports, and so rerun every planning and report action; the tables name the
kinds; the tests that a check before layout leaves to the check after layout,
which follow from the spec, its report names ("A spec check before layout reads
none of the block's layout, ..."), and the two compose: a test that
`unsimulated` leaves out waits for no check. Such a target is unfinished, as a
block without a spec is ("A block may lack a spec; then nothing may use it, as
nothing can judge it"): nothing has judged the statistics that its use requires,
and a parent sees nothing of that, in its own sign-off table, its children test
or its BUILD file, so a parent would rely on statistics that nobody simulated,
which a parent's own Monte Carlo covers only where its spec has such tests. So
its `name` and its `name_<pdk>_gds` fail to build, saying so, and it is
`name_library`, which its package, scratch code and framework_tests can use
(signoff.md, "A block that lists what a foundry or its use rejects is
unfinished, ..."). The StrongARM's four tracks and the double tail's procedural
layout, `double_tail_procedural`, leave both out (blocks.md, "A block is its
schematic, bench and spec, ..." and "The double tail's procedural layout is a
block of its own, ..."): their Monte Carlo and gradients' tests take about a
third of the solver actions of each of the StrongARM's and the double tail's
spec checks, as their BUILD files count. A sweep chooses its tests itself
(`tests` in its file), as before. *Rejected:*

- such a target usable by other blocks (its nominal requirements are checked
  before and after layout, and a parent's own Monte Carlo and gradients simulate
  the child's devices, but only where the parent's spec has such tests, and its
  use's limits on its statistics would stand in its requirements unchecked, with
  nothing in the parent's files to say so; the user, 2026-10-31: "This could
  mark the block as incomplete as some of the other attributes do");
- entries of `unchecked` in the exceptions file (`check: "monte_carlo"`):
  `unchecked` says that a check has nothing to read, a fact of the use that its
  test requires and refuses, and reaches tests, tables and
  `name_<pdk>_signoff_data` alone ("A check's accepted shortfalls and opt-outs
  live in the target's exceptions file; ...", signoff.md), where this is a
  choice, which changes what the actions run;
- running the tests and ignoring their results (the simulations would cost what
  the opt-out saves);
- the reasons in the actions' arguments (an edit of one would rerun the target's
  planning and reports for nothing that they compute);
- a field of the report that names the tests left out (above);
- naming the tests to leave out, rather than the kinds (a renamed test would
  leave its opt-out stale, and the kinds are what costs).

**The tests that a spec marks `run_only` are all that its checks run, for a
reading: the check's test fails while any test is marked, no table rates such a
check met, and the lint refuses the marks (decided by the user, 2026-12-23).** A
downstream charge pump redrawn several times a day asked each draw a narrow
question, a few tests at a few conditions, of a post-layout pool of 1,128
sessions, about 4 hours at 3 jobs; the check's `--test`, which selects from the
reports, shortens nothing, so its agent cut a copy of the spec by hand at every
reading, found by trial which measures the kept expectations read, restored the
spec after, and could quote a reading only as a reading, not as the check's
verdict. `run_only = True` on a test (format.proto's `RunOnly`) is the mark:
where the spec marks any, `spec_runner::plan::checked`, which the planning, the
reports and a look's account of its pool share, keeps the marked tests of those
that `unsimulated` leaves, before it leaves those that need the drawn layout to
the check after layout, so a marked test that does waits as any does and an
unmarked one waits for nothing. A marked test is whole, its measures and
expectations with it, and its calls keep the whole spec's ids, so that a
transient's or a DC sweep's session is the whole check's request and comes from
the disk or remote cache when the marks go ("A solver session is keyed by its
request, ...", netlists_and_simulation.md); operating points and AC analyses
share sessions by their stage's members
(ledare/toolbox/ngspice/docs/decisions.md, "Requests that differ only in their
testbenches' own sources' DC values ..."), so a narrowed check's sessions of
those are its own. Marks that `unsimulated` leaves none of are refused, as the
check would run nothing; a sweep's `tests` select before the marks, so marks of
none of them narrow nothing. A mark may state conditions in place of `True`, a
sum of products as a test's own are,
`run_only = corners("tt") * temperatures(27)`: `plan::effective_test`, which the
planning, the reports, a look and the verification view share, keeps of the
conditions that the check runs, after `after_layout`'s where it narrows them,
each that agrees with a condition of a branch of the mark's on every axis that
the branch names, as a look's `where` chooses (`spec_runner::matching`, which
both read; the runner's crate, not the fixtures', which the sign-off programs
link), each by its index among all of the test's, so that its calls are the
whole check's. So `corners("tt")` keeps every condition at tt, and one formula
bound at the top, which the reporter's readings wanted of every kept test, marks
several tests, each keeping what it has of it; a branch that keeps none of a
test's is no error, a mark that keeps none of them is, on the check where it
keeps none, and a reduction over conditions runs each of its groups whole or not
at all, as `after_layout`'s subset does (`groups::whole_marked`). A look's
`where` of a condition that a mark leaves out says so, and of one that
`after_layout` leaves out names what `after_layout` keeps
(`EffectiveTest.unmarked_run_indices`). The verification view doesn't tell a
mark's omissions apart: where after layout `after_layout` narrows a test, it
marks each condition that the check didn't run "not run after layout", those
that a mark left out among them, and where it doesn't, a condition that a mark
left out has no result. The report records what the marks narrowed the check to,
`SpecReport.run_only`, the kept tests and those left out, and of each kept test
that ran, how many of the conditions that it would run but for its mark's it
ran, every shard whole, which the merge holds alike; `postlayout_subsets` stays
`after_layout`'s own, which the spec test says that it narrows a test to where a
mark narrows it further, with no count of what it left unchecked; the field
changed spec_report.proto, which every planning and report action imports, so
they all reran once, which the user accepted (where `unsimulated`'s reports name
no test, above, saving that rerun cost almost no code, as its reasons reach the
readers apart anyway). The check's test (ledare/spec/reading.py) says the
narrowing under its heading, prints the marked tests' verdict, then fails, its
last line saying how many of the check's tests ran, which marked tests need the
drawn layout, which a check before layout doesn't read (the words that every
reader shares, which promise no check after layout, as a target without a layout
has none), whether those that ran pass, of them those that its `--test` selects,
and that the check fails while the spec marks `run_only`: the larger risk is an
agent that reads PASSED as the suite's verdict, which a stray commit is not. A
narrowed check judges no entry of the exceptions file of a test that the marks
leave out, which has no summary of its, nor says that a declined or overridden
mismatch estimate rests on nothing, as the tests that rest on it may be those
left out: either would fail the marked tests' verdict on what wasn't run. The
sign-off table rates the Spec line Not OK, saying the same of each narrowed
check, and each guideline line that a spec's limit holds (spec_held.rs) that it
would rate OK, Unchecked, saying so. The lint refuses each mark where it stands
(`spec_format::run_only_marks`, `spec_fmt --lint`, which `ledare_lint`'s `spec`
checker runs, so that every project that lists `spec`, the template's among
them, has it without an edit); the formatter prints the mark first in its test,
beside the test's name, and its check accepts it, so that `format.check` never
fails what `format` wrote. Ledare's own lint has no `ledare_lint`, and its merge
train runs `bazel test //...`, where a committed mark fails the block's checks'
tests. *Rejected:*

- `--test` reaching the pool's planning by a Starlark flag on the block's own
  check (its reports at the full check's paths, which a table rendered from the
  build's outputs could take for the whole check's; the stale-results workaround
  pruning the full pool's results to the subset's, which a full check then
  fetches again, or simulates without a disk cache; one flag on every check of a
  `//...` build);
- a `manual` target per check selected by flags, `<check>_partial` (2S+5 more
  targets per check of S stages; Bazel discards its analysis cache whenever a
  flag's value changes, at every reading; and its pool builds the block under
  test, and the reduction under `pex`, again at paths of its own);
- the selection on `spec(...)`, tests by name with one set of conditions (a
  person scrolls to the file's top and types test names; a test's mark stands
  where the test does);
- the name `only`, Mocha's (`only = only()` stutters, and Mocha's `it.only` is
  no common knowledge), and `focus`, RSpec's and Jasmine's (it doesn't say that
  the other tests aren't run);
- the refusal in `format.check` too (it would fail what `format` just wrote);
- a checker of its own in `ledare_lint` (each project made from the template
  would add it by hand, as the template lists each checker);
- the check's test passing on narrowed reports, the lint the only guard (an
  agent reading PASSED of a narrowed check);
- the guard in a sign-off test (none reads a spec's reports, so it would take a
  new dependency, and the check's test would still be green);
- the check's test reading the spec for marks (a new input of every check's
  test, where the report says what it ran);
- a mark of expectations inside a test, its measures following from what they
  read (the reporter cut two tests so, but whole tests answer in minutes too,
  and a test can be split): left until it costs again;
- a mark's conditions held to be the test's own, as `after_layout`'s are (one
  formula couldn't mark tests of different conditions; the user chose the
  intersection);
- a mark's conditions matched whole, `Condition` by `Condition` (a branch that
  names the corner alone would choose only the nominal temperature and supply,
  where a look's `where` of the same text chooses every condition at its
  corner);
- a branch that keeps none of a test's conditions refused, as a look's `where`
  refuses one (a formula shared by tests of other conditions would be refused).

## Quantities and units

The library of quantities and their units and the loader's checks
(proposals/done/units.md). The proposal gives the units and what they mean;
these entries are the choices that a change to the library, or code that uses
it, respects.

**Quantities' units are one library in Rust, the package `ledare/quantity`,
which depends on no other package of Ledare's, and Python reaches it only
through `quantity.py`.** The package holds `quantity.proto` (`ledare.Quantity`
and `(ledare.dimension)`, number 50003, beside parameters.proto's options), the
registry, the crate `quantity` and its extension, `ledare.quantity._quantity`
(pdks_and_tools.md, "Ledare's Rust reaches Python through PyO3 extensions,
..."), which only `quantity.py` imports. Parsing, dimensions and conversions are
the crate's, and `quantity.py` walks messages and names their fields, so that
the data format's loader in Rust and the spec runner in Python give the same
answers (proposals/done/units.md, "Why" and "The library"). It isn't
`ledare/units`, which in Python would clash with `ledare/units.py`. *Rejected:*
the proposal's "An existing library"; a second implementation in Python, for
speed or convenience (the two would drift, and the user's plan moves the checks
to Rust); the units in the layout's crates (specs would carry the layout).

**The registry is data, `registry.txtpb`, compiled to binary by the build and
into the crate by `include_bytes!`, and checked when the crate first reads it.**
So block code reads no file, an edit of a comment reruns only the compile
(pdks_and_tools.md, "A PDK's descriptor and sign-off file are compiled to binary
protos, ..."), and a unit is added by data. The checks are `Registry::new`'s:
every symbol once, ASCII letters or `%`, and not `any`; no symbol that a prefix
and a symbol that takes it spell, nor a text that two such pairs spell, nor
`any`, so that a symbol has one reading; each definition in symbols before it;
one normative unit of each dimension; no prefix on a scale, a level or an
absolute temperature; one level of a ratio; and a level's reference of power
degree 1/2 or 1 (the degrees that have levels); a composition (below) that is a
basis of the base dimensions. A registry that fails them panics where it is
first read, and the crate's test reads it. The derived units' kinds are a oneof
(`normative`, `scale`, `temperature`, `level`), and the normative units of SI's
named products are defined in the units before them, `V` as `W/A`, with a factor
where the gram needs one (`W` is 1000 `g*m^2/s^3`). *Rejected:* the units in
Rust code (a table that only a programmer edits, which the proposal makes data);
the file read when a program runs (block code reads no file).

**A unit expression has one grammar, by which each text has one reading: a
symbol is read whole where the registry has it, else as one prefix and a symbol
that takes it; a solidus is followed by one factor; an exponent is an integer of
2 or more or a fraction in lowest terms; no unit has spaces; and a unit is at
most 100 characters long and has at most eight nested groups in parentheses.**
expression.rs gives the grammar. `V/A/s` and `V/A*s` are refused, as SI refuses
them, since readers read each two ways: `V/(A*s)` or `(V/A)/s`. No exponent is
negative, so that a ratio, which only `/` makes (below), isn't written `V*V^-1`,
and `^1`, `^0`, `^(2/4)`, `^(2/1)` and `1^2` or `(1)^2` are refused as saying
nothing. A unit may still be spelled several ways (`V*A` and `A*V`, `V` and
`(V)`): what holds is that each text reads one way. The bounds keep the parser's
recursion, which is once for each group (an exponent's fraction is none), and
every unit's size, small: no unit that a figure states comes near them, and one
past them is an error, never a crash. A product and a quotient of units are made
as expressions of the units as written, each in parentheses where its operator
needs it (`quotient("V/V", "%/mm")` is `(V/V)/(%/mm)`), never by reducing
dimensions. *Rejected:* `/` chaining left to right (`V/A/s` would read as
`(V/A)/s`, which a writer of `W/m*K` didn't mean); signed exponents (`V*V^-1`
would be `1` where `V/V` isn't); products by juxtaposition, `V A` (a symbol
could be read as two); refusing redundant parentheses for one spelling per unit
(a product's order would still give two).

**Two units are of one dimension where a value converts from one to the other,
and like units cancel, as in SI: a quotient of two units of one dimension,
`V/V`, `A/A`, `W/W`, `F/F` or `m/m`, is of none, `1`'s, by step 5 of the
decibels and ratios proposal, which replaced the user's decision of 2026-11-19
that a ratio is a dimension of its own.** A dimension is a product of base
dimensions, each to a rational power, so that `V/V`, `A/A`, `W/W`, `%` and `1`
are one dimension, `V*(V/V)` is `V`'s and a feedback factor, `Cf / (Cs + Cf)`,
scales a gain into a limit of its own unit (quantity_tests.rs,
`like_units_cancel`). A unit keeps the text that it is written or computed in,
so that a gain's field, its limit and its report still say `V/V` and a reader
sees what was divided; no rule of a value reads that text, as no rule reads `%`
but as 0.01. Two rules of presentation do: a table writes a value of no
dimension as recorded, as a prefix on its leading symbol would read as another
unit, `mV/V` of `V/V` ("A table writes a quantity's figure with the prefix that
the library chooses, ..."); and a measurement type's figure draws a gain on its
axis in dB at the power degree of what its unit is written as a ratio of, 20
log10 of `V/V` and 10 log10 of `W/W`, as the type's own plot computes its dB
(`quantity::plotted`), since a type's figure has no other word for which a gain
is, where a spec's conversion names it. The language's bare number, one written,
a numeric field's or `condition().supply_scale`, is told from a quantity in `1`
by a statistic's arithmetic, which reads the expression's tree and no unit, and
which gives both one value since the proposal's step 8, a number scaling where a
quantity multiplies and shifting a statistic of no dimension as the quantity
that it is in `1` ("An expression of a Monte Carlo statistic is the estimate's
arithmetic, ..."). `dB` converts to no linear unit, as it doesn't say whether
its ratio is of amplitudes or of powers ("Arithmetic on quantities follows its
operands' kinds, ..."): `amplitude_db` and `power_db` state a ratio in dB, each
naming which, of any value of no dimension, `A/A` and `F/F` as `V/V` and `1`. A
quotient divides its units' factors, so that like units' cancel exactly,
`deg/deg` to 1. `degC` alone is a dimension apart from `K`; in a compound it is
`K`. A field states its dimension with its kind, a linear unit, `"dB"`, a level
or a compound with a logarithmic part, or `"any"` ("Every Quantity field of
every proto states its dimension and its kind, ..."), and a field of `V/V` takes
any linear unit of no dimension, which is read in the field's declared unit,
`500 mV/V` as `0.5 V/V` ("A computed value is in the unit that its operators
give, ..."). A ratio of currents held to a limit in `V/V` is accepted, as in SI,
and so is a sheet resistance compared with a resistance ("A square, `sq`, is a
number, ..."): the proposal's "What it gives up", where no case is known in
which the check found a mistake. *Rejected:* a ratio a dimension of its own, the
user's decision of 2026-11-19 (`V/V`, `A/A`, `W/W` and `1` four dimensions, so
that `dB` read its factor from them, `(V/V)/(V/V)` 1, so that a relative error
was a number, and `V*(V/V)` no `V`: each rule had its reason and together they
surprised, every spec that used a computed ratio as a factor carried a
workaround, `/ q("1 F/F")`, and both agents of the spec reductions' reading test
wrote `to(x * (a / b), "V")`, which was refused; once a conversion names 20
log10 or 10 log10, no unit needs to); `V/V` kept apart from `1` to tell a
signal's ratio from a relative amount (it protected a `within` that lost its
suffix, which the keyword now states, by a rule that no engineer reads into the
unit); a conversion checked against its argument's unit, `power_db` refusing a
value in `V/V` (a rule that read a unit's text would keep `V/V` apart from `1`
by another door, and would hold only where a value's text survives its
arithmetic); a figure's degree declared by its type (one more thing to declare,
for a figure alone, which no spec reaches).

**A square, `sq`, is a number, a scale of `1` of no prefix, and a sheet
resistance is per square, `ohm/sq`, of a resistance's dimension, by step 5 of
the decibels and ratios proposal: so that a strip's squares, its length over its
width, a quotient of two lengths, times a sheet resistance is a resistance in
`ohm`, as like units cancel.** A spec of data reads an exact length as a
quantity of length (bench_format.md), so a count of squares,
`p().unit_length / width`, is `nm/nm`, of no dimension (the entry above);
`ohm/sq` times it is `ohm`, the values multiplied and nothing converted. The
PDK's descriptor states both of its sheet resistances, a resistor class's
`sheet_resistance` and the models' `diffusion_sheet_resistance`, in `ohm/sq`,
and every reader reads them in `ohm/sq`, which converts to `ohm` and back, the
value unchanged, as a table writes one with a prefix, `kohm/sq`
(quantity_tests.rs, `a_square_is_a_number`). What is given up is a sheet
resistance told from a resistance: one compared with a resistance is no longer
refused, and sheet resistances are the PDK descriptor's, which Ledare's code
reads. *Rejected:* `sq` the ratio of two lengths, `m/m`, a dimension of its own,
the user's decision of 2026-11-19 (no ratio is a dimension of its own since step
5, so that `ohm/sq` was `ohm` over a ratio that no other unit wrote);
`ohm/(m/m)` written out (the same dimension, which a reader of a descriptor
reads less readily than the conventional symbol); a length read as a number of
nanometres (the user's choice was a quantity of length).

**A ratio of two quantities of one dimension is stated in that ratio's unit,
`V/V` or `A/A`, and so is a requirement on it, so that a report records the unit
that says what was divided, by the user's decision of 2026-11-19, which step 5
of the decibels and ratios proposal keeps as a convention of records where like
units cancel.** Since step 5 a ratio of like units is of `1`'s dimension ("Two
units are of one dimension where a value converts from one to the other, ..."),
so the rule no longer holds a spec to anything: a ratio in `V/V` compares with a
number, and a ratio of capacitances scales a gain. It keeps what a record says.
A ratio that a spec of data computes, the voltage divider's output over its
supply, `divider.voltages["out"] / condition().vdd`, is in `V/V`, where its
Python bench wrote it in `1`; its spread's limit, `max_ratio_3sigma`, is a field
of `V/V`; and a target that is a ratio of counts, a number, is stated in its
ratio's unit where a ratio is held to it, the divider's `q("1 V/V") * target`
and the current mirror's `q("1 A/A") * p().ratio`, so that their reports record
`V/V` and `A/A`, as they did before step 5, which dropped neither. The mirror's
spread over its target, a quantity, is their ratio, of no dimension, which its
limit in `1` records, `3 * sigma(...) / target`; until step 8 a statistic over a
quantity was an estimate of a number, which the spec stated in `1` by hand,
`to(..., "1")`, a conversion since, which the spec dropped, its records the
same. The divider's spread is over its target as a number, so it stays in `V/V`,
a spread, which holds `RESISTOR_SIZE`. So the divider's `ratio` and
`ratio_3sigma` moved from `1` to `V/V` at its port, every value the same
(proposals/done/measurements.md, step 6), and the mirror's spread's limit stays
in `1`; the mirror bank's ratios follow in `A/A` at its port. A relative
tolerance, `max_ratio_error`, and a fraction that scales a quantity into a limit
of its dimension are numbers, in `1`, as the OTA's `*_per_supply` are, and the
power switch's drop per supply and its off current per load. A ratio that a spec
computes of two quantities of one dimension and uses as a factor, as the
amplifiers' feedback factor, the feedback capacitance over the sum of both,
scales a gain as it is: the three amplifiers' specs dropped the quotient by
`q("1 F/F")` that it took before step 5, and the fully differential OTA's bench
keeps its product by `q("1 V/V")` and its quotient `feedback / q("1 V/V")`, by 1
each, as rewriting it would re-run its simulations. *Rejected:* the two targets
written as numbers (their reports would record the ratios and the mirror's mean
in `1`); a function that states a ratio of one dimension in `1` (`to(x, "1")`
states it, as a ratio is of `1`'s dimension); a custom measurement type that
gives the ratio in `1` (it hides the same choice in Python).

**What the proposal leaves open of levels: a level over a unit of `Hz`'s
dimension or its square root is a density, over any other unit a slope; a
slope's numerator is a difference in `dB`, whichever its level's reference; `dB`
of a ratio has no normative unit, and converts to no linear unit, nor a density
of it to any other unit; a compound unit with a logarithmic part takes no
arithmetic.** So `dBm/kHz` is a density as `dBm/Hz` is, 30 dB above it, and
`dBm/K` is `dB/K`, as a difference of two levels in dBm is in dB. A level of a
ratio doesn't say its power degree, so `dB/Hz` converts to neither `dB/kHz` nor
`(V/V)/Hz`, and `normative("dB")` raises, where `normative("dBm")` is `W`. A
slope's or a density's arithmetic, a bare number scaling it and a quantity of
its denominator's dimension applying it, waits for a block that states one (the
decibels and ratios proposal's step 4): no arithmetic takes one, a gain in dB
over a temperature is refused, and so are a statistic, a sensitivity, `sum` and
`peak_to_peak` of one; `min`, `max`, `greatest` and `least` order it, and `to()`
converts a density against a reference to and from its linear unit. Zero
converts to -inf and a negative value raises, NaN stays NaN; in a spec's
expression, zero's -inf comes of a conversion that names it, `amplitude_db(x)`,
`power_db(x)` or `to(x, "dBm")`, reaches a comparison as it stands, and composes
as the 0 that it is ("Arithmetic on quantities follows its operands' kinds,
..."). What expectations read of a unit (proposals/done/units.md,
"Expectations") is the crate's: `difference_unit` (`dB` for a level, `K` for
`degC`, the unit itself for any other, a slope's too) and `has_true_zero` (false
for levels and `degC`, true for linear units and slopes, whose 0 is no drift).
*Rejected:* a slope's numerator keeping its reference (`dBm/K` and `dB/K` would
be two dimensions of one figure).

**A table writes a quantity's figure with the prefix that the library chooses
(`with_prefix`), and a functional check's number as recorded; no reader accepts
a number with a unit string, which no report of this revision holds.** A report
records a figure in its spec's unit, prefix and all, and a table chooses the
prefix that suits each figure, on the units that take one, so that 0.5 dBm
doesn't print as 500 mdBm (proposals/done/units.md, "What stays out").
`with_prefix(value, unit)` puts the engineering prefix on the unit's leading
symbol that brings the value into \[1, 1000), or \[1, 1000^n) under a whole
exponent n, converting it straight from the recorded unit, where that symbol
takes a prefix, its exponent is whole and the unit is linear of a dimension; the
candidate unit must parse and be of the recorded unit's dimension. Anything
else, a level, a slope, `degC`, a unit of no dimension (`V/V`, of which `mV/V`
reads as another unit, as like units cancel), `LSB`, `m^(1/2)`, a candidate past
the registry's bounds or prefixes, a subnormal value, gives the figure as
recorded; a sheet resistance, of a resistance's dimension, takes one, `kohm/sq`.
A measurement says that it is a quantity's (`Measurement.quantity`), and the
datasheet and a sweep's table write it through `prefixes.quantity_text`. The one
measurement that isn't, a functional check's (`is_true(...)`), records 1 or 0 of
no unit, which tables print as recorded. Every reader of reports that a build
runs, the tables, the merges of shards and the spec test, reads reports that its
own build wrote, so none keeps the prefixes that tables chose for a number with
its spec's unit string, which the core no longer takes (step 3 of
proposals/done/units.md); a report that an earlier revision saved, which the
datasheet's command line reads by its path, prints such a number as recorded,
with its unit. Reports and tables leave out a number's unit, `1`, and set a unit
that starts with a digit, `1/K`, apart from its value (`prefixes.joined`), as
"0.0251" would misread 0.025 in 1. *Rejected:* the prefix on every unit, as
before (`mdBm`, `mmV`, `2 mm^(1/2)` of 0.002 m^(1/2), 32 times too large); the
choice in Python, by a regular expression of the unit (unit logic is the
library's, and it overflowed and printed units that don't parse); the tables'
own prefixes kept for a number with a unit string (no report that a reader reads
holds one, and the path would stay untested).

**A dimension's normative unit is the one that the registry names for it, else
its composition from the registry's composing units, the same for every spelling
of the dimension.** So `V*A`, `kg*m^2/s^3` and `W` are `W`, `uA` is `A`, `mV/V`
and `%` are `1`, as like units cancel, and `V/(%/mm)` and `V*m` are both `V*m`:
statistics are of samples in it (proposals/done/units.md, "Expectations"), so
that one of gains in `V/V` is in `1`, which a record states in its limit's unit,
`V/V`, the figure unconverted. A named unit is a base dimension's (`K` for a
temperature's differences), or a normative unit's. Any other dimension is
written as the powers of `composition`, `LSB`, `V`, `A`, `s`, `m`, `K` and
`rad`, in that order, a negative power in the denominator and a positive power
of `s` as `Hz` in it, as the unit whose dimension is its inverse: `LSB*m/V`, `m`
of `(V/V)*m`, `V/Hz^(1/2)`, `V^2/Hz`, `V/s`, `1/K`. The volt stands in for the
gram, which no analog figure states. The composing units are symbols without
prefixes, which the registry checks, so that each writes one factor. A dimension
that the grammar's bounds can't write, as `g^34`'s `V^34*A^34/(Hz^102*m^68)`,
has no normative unit: `normative` says so. A level's normative unit is its
linear unit's (`dBm` `W`; `dBm/Hz` `J`, which is W/Hz's dimension), a slope's is
`dB` over its denominator's, and `degC`'s is itself. *Rejected:* the unit as
written with each symbol in its normative unit (`V*A` would stay `V*A`, and
`V/(%/mm)` would be `V/(1/m)`); the base units alone (`V*m` would be
`g*m^3/(s^3*A)`, a thousandth of it); a search for the shortest product of named
units (its ties need an order of preference, and none writes both `V/s` and
`Hz/V`, which the composition writes `1/(V*s)`).

**A unit's factor keeps its power of ten apart, exactly; a conversion scales a
value's shortest decimal by adding to its exponent and reads the result, which
rounds once; and a level's logarithm is of the ratio to its reference, in parts
where that would overflow.** So 37575 nm is 37.575 um, the double that "37.575"
reads as, 5e-05 A is 50 uA, and 1 Qm is 1e60 qm: a layout's width in nm meets a
limit in um without an ulp between them. A prefix is a power of ten, and a
registry factor is read as its shortest decimal's mantissa and exponent (1000 is
10^3); a mantissa that isn't 1 (`deg`, `dBu`) multiplies the value's mantissa,
in \[1, 1000), and the other unit's divides it, before the shift, so that a
value at a reference reads exactly 1. A subnormal value is read by its value to
40 more digits, as its shortest decimal identifies it but may be a percent off
(5e-324 V is 4.94e-318 uV). A level's log10 is of the value's ratio to its
reference, so that the reference, as √0.6 V in dBu, is exactly 0, and the
mantissa's plus the exponent where the ratio isn't a normal double; a level's
value is 10 to its fraction shifted by its whole decades, split toward 0, so
that 0 is the reference exactly and -1e-15 dBV keeps its precision, and nothing
overflows or underflows between: 1e308 W is 3110 dBm, 3090 dBm is 1e306 W, 2e306
rad is 1.146e308 deg, and -5e-324 uV raises, as its sign is read before anything
scales. A unit's exponents are at most 99 and its powers of ten at most 400, and
arithmetic on them is checked, so that a conversion's work doesn't depend on its
units and no unit panics. *Rejected:* one double factor per unit
(`37575 * 1e-9 / 1e-6` is 37.574999999999996, which fails `at_least` 37.575);
multiplying by exact powers of ten in steps (each step rounds, 1 Qm was
1.0000000000000001e60 qm, and the steps' number grew with the power); products
before the logarithm (1e308 W in mW overflows).

**A quantity's value and unit have explicit presence, and the loader's checks
are `quantity.py`'s.** `quantity.proto` is of edition 2023, as units.proto is,
so that 0 is a value and a missing half is told apart. `check(message, source)`
holds each quantity of a message, nested, repeated and in maps, to both halves
and to its field's kind and dimension, and refuses a Quantity field without
`(ledare.dimension)`, or with one that the registry doesn't read, as an error of
its type. `check_override(changes, source)` holds an override, parsed as a
message of its type as a sweep's snippet is, to set each quantity whole, so that
`{"value": 100}` over `40 dB` is refused rather than read as 100 dB, and
`check_values` holds a BUILD file's dict so, which reaches a block through
`ledare_values` (blocks.md, "A block's parameters and requirements are compiled
to deterministic binary protos ..."), reading the dict itself, as `with_values`
does, rather than through json_format, which reads `None` as unset and `"1"` as
1: each quantity a dict of a number and a str, which needs no call of
parameters.py's. *Rejected:* `LEGACY_REQUIRED` halves (a message without one
can't be serialized, and an override's snippet is a message that sets part of
another); proto3 (the framework's own protos are, but a file that people write
is of edition 2023, as blocks.md's "Block parameters and requirements use
protobuf editions, ..." says).

**parameters.py calls the loader's checks wherever a block's parameters or
requirements are read or merged, so that a quantity is refused where it is read,
naming the file or the source and the field, before anything is built from it.**
Every reader goes through the same Rust validation core: the build's merge
actions (`//ledare/params:merge_parameters`), the actions that write a dict's
values (`//ledare/params:write_values`), the descriptions' loader
(ledare/block.py), the sweep, and every check that reads a built `.binpb` file
(`parameters.py`, `requirements.py`). `parse` checks a file's quantities as it
parses them, before a dict merges over them, so that a dict's whole quantity
can't hide a file's half one; `check_fields`, which every complete message
passes, a built file, a variant's or a sweep's, checks them again beside the
required fields and the ranges; `with_values` holds a BUILD file's dict
(`check_values`), `replaced` a variant's file and a sweep's snippet, each of its
axes' too (`check_override`); and `cleared` refuses a path into a quantity,
which is cleared whole. A file or a snippet sets each field once: block and
variant `.txtpb` files compile on their own in Stage 1 via
`tools/proto/binary_proto.bzl` (`--allow_partial --allow_extensions`), which
enforces single assignment and refuses expanded `google.protobuf.Any` syntax
(`[type/Name] {...}`, requiring explicit `type_url` and `value`; no block proto
uses `Any`), while a sweep's variant and each of its axes parse on their own
into a fresh message via `text_format.Parse`, which likewise refuses a singular
field set twice, a message or an extension too, and a second member of a oneof.
Each fragment's quantities are checked alone before it merges over anything, so
that two halves, `{ value: 90 }` and `{ unit: "degC" }`, never combine into one
whole quantity, nor does a later member erase a quantity of the wrong dimension.
A map's key written twice keeps its last entry, as protobuf keeps it, which is
then checked whole; no proto has a map of quantities yet. A snippet that set a
field twice took the later value under `text_format.Merge`, which no sweep or
variant in the repository did. `check`, `check_override` and the replacement
read the extensions that a message sets too, which its descriptor's fields don't
list, and a variant in another package sets an extension where its own
`(ledare.variant)` exposes it, named by its full name. *Rejected* for the
fragments: Merge with a hand-written walk of the text's tokens that refused only
what would hide a quantity (a second parser of the text format, which missed an
omitted map key, a duplicate extension, an expanded `Any` and a delimited field,
and refused valid text). A QuantityError becomes a ParameterError, which every
reader already reports. A required quantity, `LEGACY_REQUIRED`, is set where it
is present, so `load {}` passes the required fields and fails the quantities:
the one says whether a use states it, the other whether it states it whole, so
that `min_phase_margin {}` is refused rather than read as a limit of 0. Block
code reads a quantity by `value_in`, in the unit that it names, so the purity
test admits `ledare.quantity.quantity`. *Rejected* for the checks: the two merge
actions alone (a sweep, a description's reader and a check would read what no
build merged); the merged result alone (a dict would hide a file's error); a
check in each reader (each new reader would have to remember it).

**A BUILD file states a quantity whole, as a dict of its value and its unit,
`{"unit": "degC", "value": 125.0}`, and a quantity merges whole.** Its keys are
sorted, as Buildifier asks of every dict. A dict or a snippet that sets one half
of a quantity is refused, where any other message merges field by field, and a
whole one replaces the base's value and unit together, so that a variant's
`{"value": 100}` over a file's `{ value: 40 unit: "dB" }` is never read as 100
dB, nor `{"value": 3}` over `2 um^2` as 3 um^2. *Rejected:* a string,
`"125 degC"` (a grammar of its own in the dict, which the file's textproto
doesn't share); a quantity merged field by field, as it would be (the override's
meaning would depend on the base's unit, which its writer may not see).

**Every Quantity field of every proto states its dimension and its kind, which
the `quantity_dimensions` aspect checks on every build, and `every_proto` on
every .proto file of the source tree; a file's quantity is of its field's kind,
which the loader holds it to where it reads it.** A field's `(ledare.dimension)`
is a linear unit (`"V/V"`, `"F"`), `"dB"`, a level (`"dBm"`), or a compound with
a logarithmic part (`"dB/K"`, `"dBm/Hz"`), and takes units of that kind alone
that convert to it (`quantity::of_dimension`;
proposals/done/decibels_and_ratios.md, "A field declares its kind"): a field of
`"V/V"` takes `mV/V` and not `dB`, one of `"dB"` takes `dB` alone, one of
`"dBm"` takes `dBm` and `dBW` and not `W`, one of `"dB/K"` takes `dB/mK` and not
`1/K`. Within its kind a file still chooses its unit, `mV` for `V`. Every reader
of a file's quantity holds it so, as each calls `of_dimension` ("parameters.py
calls the loader's checks wherever ..."): a block's or a variant's parameters or
requirements file, a BUILD file's or a `.bzl` macro's dict (the SAR ADC's
`preamplifier_min_gain`, `{"unit": "dB", ...}`, for the preamplifiers' field of
`"dB"`), a sweep's variants and the values of its axes (a `grid()`'s, which
merge as a variant's dict does), and a snippet. The other files whose figures a
spec reads by name are held so where the build compiles them, by
`//ledare/params:check_quantities` (ledare/checked_quantities.bzl), which writes
the file that their readers read, the compiled bytes unchanged, once each
quantity passes, so that no reader reads one that it refused: a PDK's
descriptor, `pdk()`, by `ledare_pdk_descriptor`, the producer that every reader
of a PDK package's descriptor names, `ledare_pdk`, its pool answers, its models'
and its sign-off configurations alike, which compiles the textproto to a path of
its own and has the check write the public `<pdk>.binpb`, its path and bytes as
before, so that nothing that reads it reruns, and `ledare_pdk` itself of a
descriptor that no such target checked; and a verification's process gradients,
`process()`, its public `<name>.binpb` of a textproto and a path of its own of a
`.binpb` given, so that no producer's file meets the check's, and the gradients
that a bench's own tool reads outside a verification, by
`ledare_process_gradients`, `//blocks:process_binpb`'s, at its path and with its
bytes as before. A PDK's sign-off configurations are read by their tools in
units that the tools name, never by a spec's expression, and aren't held so. So
what an expression of a field computes doesn't hang on the unit that a file
states, and the checker, which types a field by its dimension (below), knows the
kind of every name before anything is simulated. The OTA's two `min_dc_gain` and
the preamplifiers' two `min_gain` are of `"dB"`, as every file that states them
writes them; no other block's file writes a field in a logarithmic unit. A
measurement type's result field states no level, alone or of a density
(`quantity::check_result_dimension`), as a type gives a figure in its linear
unit ("Every measurement type — library and block-specific alike — gives each
figure in one unit, ..."): the type's description refuses such a field where it
is made and where it is read, and its program at every request, before it plans,
advances, extracts or shows (`program.py`'s `_respond`, each request's error its
own), so that a run that never asked for a description, as `testing.executed`,
simulates nothing of it; and its extraction again (`quantity.check_result`, the
runner's `figures.rs`). A fixture's parameter states none either
(`names::dimension_refusal`), as an element's value is linear. The checker holds
a bench's expression to a type's parameter, an element's value and a fixture's
parameter by conversion alone (`check.rs`, `converts`): an expression is the
bench's own text, whose arithmetic decides what a value in dB or a level means,
where a file's unit is one that the spec doesn't show. .bazelrc applies the
aspect as it applies `pdk_names` (pdks_and_tools.md), following every attribute
through which a rule reaches a proto (`deps`, a buffa_rust_library's `srcs` and
`proto`, `data`): on each target of the main repository that has a ProtoInfo, an
action reads the descriptor set of its own files and fails for a Quantity field,
of a message, a nested message or an extension, singular, repeated or a map's,
whose option is the map field's, that states no dimension or one that
quantity.py refuses, a unit that the registry doesn't read. So a focused build
checks the protos that it compiles. `//ledare/lint:every_proto`, which
`bazel test //...` builds, compiles every .proto file of `@proto_sources`, a
view of the source tree that watches its directories, as `@textproto_sources`
does for the textprotos' headers, leaving out `scratch` and Bazel's output
links: the checked-in files and any other that those directories hold, untracked
ones too. protoc compiles each on its own, as two may define one name, its
imports from the tree and from the pinned protobuf's descriptor.proto and
well-known types. So a proto of a `manual` target, or of none, is checked too,
and a new one as it is added, with no list to keep: a field states `"any"` where
its dimension differs from record to record, never nothing by omission. On a
measurement type's result message, the same option also states the exact unit
string that the type returns for that field (enforced both by
`quantity.check_result` in `program.py` and at the runner's extraction boundary
in `ledare/spec/runner/figures.rs`), while fields of requirements, parameters
and PDK files keep the meaning above (any unit of that kind and dimension). A
field is exempt only where `_EXEMPT` in ledare/lint/quantity_dimensions.bzl
names it, quantity_test.proto's `Undeclared.load` and `UnreadDimension.power`,
which show `check`'s refusals; an exemption of a field that needs none fails
too, so `every_proto` passing shows that it read them. The checker's own test
makes its malformed descriptors. *Rejected:* a test of a list of protos, or of
those its deps reach (a proto that neither names goes unchecked); a rule that
depends on every proto_library (a list again); importing every `_pb2` module by
reflection (a test imports only what it depends on, which names them again); a
genquery of `//...` (its scope must be listed); the aspect alone (`//...` leaves
out a `manual` target, and a proto that only `data` reaches); one protoc run of
every file (two define `ledare.routing.Difference`); `check` alone (it reads
only the fields of messages that a file sets, and no proto that no loader reads,
as a report's); presence alone (a dimension that the registry doesn't read would
pass, and every quantity of the field then fail). For the kinds: a field of a
linear unit that takes `dB` or a level of its dimension (a file's unit would
choose what an expression of the field computes, `0.9 * r().min_dc_gain` 90 % of
the gain in `V/V` and 0.9 of its dB in `dB`, and the checker, which reads no
file, would type the field in a kind that the run doesn't give;
proposals/done/decibels_and_ratios.md, "A file's unit changes what a spec
computes"); a file's value converted to its field's unit as it is read (a
tolerance of 0.05 dB in a field of `V/V` would become 1.0058, and a report's
limit would no longer be the figure that its file states); a level's dimension
stated by its linear unit's alone, `"W"` for a field in `dBm` (the field
couldn't say which kind it takes); the PDK's descriptor checked by a validation
action of `ledare_pdk`, as its name is (the readers would run beside the check,
`--norun_validations` and a reader in the exec configuration would skip it, and
the pool answers and the models' and sign-off configurations read the
descriptor's own target, not `ledare_pdk`'s); the checked descriptor at a new
path of `ledare_pdk`'s (the path, which every PDK's manifest records, would
change, and with it everything that reads the manifest); a result field's level
refused by the proto lint (it reads protos apart from the types that name them,
so it can't tell a result's field from a requirement's); a result's schema
checked only where its type describes itself (a standalone run asks for no
description, and would plan and simulate before its extraction refused the
result).

**A report's condition records its temperature, its supply and the block's own
dimensions as quantities, and prints each as recorded, its unit after its value;
a sweep takes quantities, which a test reads through `value_in`.** A group's
measurement of a reduction over conditions, which `Measurement.group` marks and
identifies, the axes that it keeps and its conditions, records of its test's
axes those that the group keeps, those that a reduction collapsed absent, its
passive corner where it keeps it, the typical one too, and of the condition's
own axes that the test doesn't state the nominal values, which every condition
of the test has, as a corner of tt and 27 degC of a test that states neither;
the report's words say it by its record, "ss, vdd 1.62 V, over temperature", and
`describe_condition` says an error at its condition, which has no record, by the
corner, the temperature and the supply that it lacks ("A reduction over a test's
conditions is held at each group of the axes that its expectation keeps, ...").
measurement.proto's `Condition` holds `temperature`, of dimension `degC`, `vdd`,
of `V`, and `swept`, a `NamedQuantity` of each block-specific dimension, a name
and a quantity of dimension `any`, each in the unit that its sweep states; the
numbers `temperature_c`, `supply` and `values` are reserved, numbers and names,
so that no reader reads a number where a quantity now is. `NamedQuantity` is a
message of its own, as `NamedValue` is the state that tests' measurements keep
(the recorded stages that `spec/merge/copy_test.py` replays).
`sweep(name, *values)` takes quantities of one dimension, a fraction of the
supply, as the double tail's `common_mode`, or an index, as the current DAC's
`output_case`, in `1`, a current in `A`, and `condition[name]` gives them, which
a test reads in the unit that it names, `value_in(condition["iin"], "A")`; so a
figure that a bench is given from a condition converts as a requirement's does.
`conditions.Condition` keeps its `temperature_c` and `vdd`, numbers in °C and V,
as benches give them to circuits, and its swept values as their names, values
and units, no message that a test could change in a frozen condition, as
`condition[name]` makes a quantity of each that is the test's own; two
conditions are one where their values are, in the same unit: 2e-05 A and 20 uA
are two, each recorded as stated. A condition prints, in reports, the spec
test's log and its cases' names, the tables and the checks that key their
readings by it (`reading.describe_condition`, `conditions.Condition.describe`),
with its value as before, `:g`, and its unit joined as a measurement's is
(`prefixes.joined`), none of a number's, `1`: "ss, 125 °C, vdd 1.62 V, iin=2e-05
A", "tt, 27 °C, vdd 1.8 V, common_mode=0.5"; temperature and supply print as
they did. *Rejected:* the prefix that `with_prefix` chooses, as tables write
figures ("iin=20 uA" of a sweep in A; a condition is where the spec measured, as
it states it, and a writer who wants µA sweeps in µA); a condition's values
compared in their normative unit (two conditions would be one whose reports
state either unit); `NamedValue` with a quantity beside its number (tests' state
would carry a report's field); the condition's numbers kept with a unit string
beside each (a unit that nothing checks).

**The crate evaluates expressions of quantities from a tree that the parser of
the file that holds them builds, never from text, and checks the tree's units
before anything evaluates it: `check` gives a `Checked` tree or every error that
it has, and `evaluate` takes only a `Checked` tree; a crate of its own converts
Ruff's tree of Python's expression syntax into it, where a quantity is written
`q("0.95 V")` (the user's decisions of 2026-11-18).** Specs, and later benches,
are to be data files that a Starlark parser reads, as Stick's front end reads
`.stk` files, so their limits, `0.95 * vdd` or `requirements.load * vdd ** 2`,
are expressions of quantities, which a spec computes in Python today, by hand
(proposals/done/units.md, "Computed limits are made by hand").
`ledare/quantity/evaluator.rs` holds the tree, `Expr<L>`: numbers, quantities of
a value and a unit, names and attribute paths, unary `+` and `-`, binary
`+ - * / **`, calls of `log10`, `ln`, `exp`, `sqrt`, `abs`, `min` and `max`, and
of the conversions between a ratio and dB, `amplitude_db`, `power_db`,
`amplitude_ratio` and `power_ratio` (the entry below), and of a look's columns
alone `phase`, `real` and `imag` (`PARTS`; "A look's column is a second walk of
a checked expression, ...", below), by their names, and an operand stated in a
unit of its dimension, `to(x, "m")` (`Node::Convert`), converted as the crate's
`convert` converts and refused for a unit of another dimension, as `dB` is of
none of a linear unit's; each node at a location `L` that its parser chooses and
that displays as a reader finds it, `3:9`. Names resolve through scopes that the
caller gives, `Units` for a check, a name's unit as its file states it or a
measurement's dimension, and `Values` for an evaluation. A check walks the whole
tree and reports each error once, at its node: a node whose operand failed
reports nothing of its own, and independent operands are each checked, so that a
checker or a GUI shows every error of a spec at once, before anything simulates.
An error names each operand's unit and location and, where there is one, what to
write instead: "can't add V (at 3:9) to A (at 3:15): an addition's operands are
of one dimension". The `Checked` tree holds each node's unit and the conversions
that its operators apply to their operands' values, the crate's, exact by powers
of ten, so that what checks evaluates in the checked unit with nothing left to
check of units: evaluation fails only where a value is out of an operation's
domain (a logarithm of 0, a negative value as a level, a negative ratio's level
in dB, a negative value's fractional power, a division by 0, a value in dB's or
a level's of -inf too), where a result isn't finite (but -inf of a value in dB
or a level, the level of 0, which a conversion gives, a name holds and the
ratio's arithmetic composes, the entry below; and except in
`evaluate_allowing_nonfinite`, which collection reductions use so `NaN` and
infinite member figures reach the reduction and its record), or where its scope
lacks a name's value or gives one that doesn't convert to the unit that the name
was checked in. A value of another unit that converts, as 1800 mV of a name
checked in V, is converted, as the check's unit is what the expression means and
the conversion is exact. `check` refuses a node deeper than 64 (`MOST_DEPTH`),
once, so that neither it nor `evaluate` recurses deeply, and a tree of any depth
drops without recursing. A reader of a Starlark-like file, of specs or of
benches, parses it with Ruff, as Stick's front end does, and converts each
expression by `//ledare/quantity:from_python` (crate `quantity_from_python`),
which depends on `quantity` and Ruff's crates, so that `quantity` holds no
parser and one piece of code reads expressions for every format: `parse(text)`
or `convert(expr, text)` gives the tree, each node at a `Location`, its range in
bytes and the line and column where it starts, or every error of converting it,
at its place. It takes numbers, quantities, names and attribute paths, unary `+`
and `-`, binary `+ - * / **`, parentheses, calls of the evaluator's functions by
position, `to` of an expression and a string of a unit, and `pi()`, the
constant, a number, and refuses anything else, as a comparison, `and`, a
subscript, a lambda, a comprehension, an f-string, a bytes literal, a keyword
argument or an unknown function, saying what an expression holds. A text longer
than 1000 bytes or nesting brackets deeper than 32 is refused before Ruff parses
it, and a node deeper than the evaluator's `MOST_DEPTH` before it is converted,
so that a valid but long expression, 100,000 additions, is an error, never a
crash. A quantity is `q` of one string literal of a number, whitespace and a
unit that the crate's grammar reads, `q("0.95 V")`, `q("-40 degC")`,
`q("5 1/K")`, `q("10 mV/(%/mm)")`, its value the double that the decimal reads
as. `q`, `to` and `pi` are words, each written before `(` alone, as Stick's
words are, so that a bare name, `pi` too, is always a scope's ("The format of
benches and specs", below). A string without a unit (`q("0.95")`, which is the
number `0.95`), without a number, or side by side with another, `q` of anything
else, and a bare string are refused, and an unknown unit at its place in the
string, or at the string where an escape hides that. A bench's call mixes
expressions with references, each a word around a string,
`amplifier_offset(follower, inp = net("inp"), span = q("0.2 V"))`, so `q` says
which string is a quantity, as `net` says which is a net. *Rejected:* a parser
of expressions in the crate (each format would have two parsers, its own and the
crate's, for one text, and the crate's errors couldn't name the file's
locations); arithmetic carried by Python quantity objects (the user's decision
of 2026-11-16; proposals/done/units.md, "Expectations"); units checked as
evaluation goes (an error would show only on the path that a run reaches, one at
a time, after a simulation, without the other operand's unit and location); a
value of another unit than the checked one refused (a check that reads a field's
dimension, as `V`, would refuse every file that states the field in `mV`); the
conversion from Ruff's tree in `quantity` (every user of quantities would link a
Python parser); a quantity as a bare string, `"0.95 V"` (shorter, but in a
bench's call it reads as a net's name does); a quantity as `quantity(0.95, "V")`
(longer, for one literal); units as names, `0.95 * V` (a unit would collide with
the names in scope, as `F`, `s` or `m`).

**Arithmetic on quantities follows its operands' kinds, by one set of rules: a
linear value adds a value of its dimension, converted into its unit, and
multiplies and divides into products and quotients of units as written; an
absolute temperature shifts by a difference of its unit, less a value of its
dimension is a difference, and takes nothing else; a value in `dB`, a ratio
written as its logarithm, takes the ratio's arithmetic alone, `*`, `/` and `**`;
a level takes three operations, `level * gain` and `level / gain`, each a level,
and `level / level`, a gain in dB; a compound unit with a logarithmic part takes
none; and a value in dB and a linear value share no operation, by the decibels
and ratios proposal's step 4.** The kinds are the crate's (`FieldKind`, `kind`,
`difference_unit`), so that a field's kind and an operand's are one, and the
rules of an `Estimate` are those of "A statistic is of quantities, ..." in Monte
Carlo statistics, which takes no value in dB or level:

- **Linear values**, as `V`, `K`, `V/V` and `1`: `+` and `-` take operands of
  one dimension and give the left one's unit, `1 mV + 2 V` being 2001 mV; `*`
  and `/` give the crate's `product` and `quotient`, never reduced, so `A * ohm`
  is in `A*ohm`, which an expectation converts to its limit's `V`, and `V / V`
  in `V/V`; a number, of unit `1`, scales a value and leaves its unit,
  `0.95 * vdd` in `V`.
- **`degC`**: `degC + K` and `K + degC` are in degC, the difference converted to
  `K`, as `+` commutes; `degC - degC` is in K, the right operand converted to
  the left's unit; nothing else, as `degC + degC`, `K - degC`, `2 * degC`, a
  product, a quotient, a power, `abs` or a negation, each refused with what to
  write instead (a negative literal, `-40 degC`, is a value, no negation). Until
  the decibels and ratios proposal's step 8 a difference came after the
  temperature that it shifted, `K + degC` refused, which a mean of temperatures
  in `degC` took either side in the runner: the checker and the runner take both
  orders alike since.
- **A value in `dB`**, a ratio written as its logarithm: `*` of two is their dB
  added, two stages in cascade, `/` their dB subtracted,
  `r().min_gain / q("3 dB")` 3 dB under the requirement, and `** n` n times its
  dB, of any number, evaluated, as its unit is `dB` whatever the exponent (the
  checker lets a formula's value stand in it, as in a number's), `sqrt` half of
  it. No `+`, `-`, negation or `abs`, each refused with what composes it instead
  (`a * b` for `+`, `a / b` for `-`, `q("0 dB") / x` for a negation,
  `max(x, q("0 dB") / x)` for `abs`); and no scale by a number, as `0.9 * x`
  could mean 0.9 of its dB, 90 % of its amplitude or 90 % of its power: the
  refusal names `x ** 0.9` and `amplitude_db(0.9 * amplitude_ratio(x))`. Over a
  unit it would be a slope or a density, which no arithmetic makes, so
  `gain / q("100 K")` is refused.
- **Levels** of a reference (`dBm`, `dBV`): `level * gain`, either way round, as
  a product is one product, and `level / gain` are levels in the level's unit,
  their dB added or subtracted; `level / level` of one dimension is a gain in
  dB, the right one converted into the left's unit first, `dBW` into `dBm`.
  Nothing else: a sum, a difference, a scale, a power (`q("0 dBm") ** 2` would
  be 0 dBm, and of the same power written in dBW, -60 dBW), a product of two,
  `abs` or a negation, each refused with what to write: `level * gain` for `+`
  of a gain, `a / b` for a difference of levels, and the value in the linear
  unit, `to(a, "W") + to(b, "W")`, for a sum of two.
- **Compound units with a logarithmic part**, a slope as `dB/K` or a density as
  `dBm/Hz` or `dB/Hz`: no arithmetic, and no arithmetic makes one; `min` and
  `max`, which only order, and `to()`, which converts a density against a
  reference to and from its linear unit, take one.
- **A value in dB and a linear value** share no `+`, `-`, `*`, `/`, `min`, `max`
  or `to()`, as the crate's `plan` converts `dB`, alone or of a density, to and
  from no linear unit; each refusal names the conversions where the linear value
  is a ratio's. So the checker's comparisons, collections and bench values
  (`same_dimension`), the runner and the core refuse a mix at the one place
  where a conversion is planned. A level and a linear value of its dimension
  still convert, as their unit fixes the conversion, but in a reduction that
  computes, `sum` and `peak_to_peak`, which the runner holds each member of to
  the reduction's kinds (`bounds::reduction_unit`), not its first alone, so that
  a level after a linear figure, of a collection that a model mixes, is refused
  as one before it is.
- **`**`** takes a number of unit `1` (or `%`, converted) as its exponent. A
  number takes any exponent; a dimensioned value's is a constant, numbers,
  dimensionless quantities and `+ - * /` of them, read exactly as a fraction of
  their shortest decimals and scales (`50 %` is 1/2), so `vdd ** 2` is in `V^2`,
  `x ** 0.5` in `V^(1/2)` and `Hz ** (1/2)` in `Hz^(1/2)`, within the grammar's
  bounds: `x ** 0.333`, 333/1000, is refused, saying `(1/3)`. The crate's
  `power` writes the unit, a symbol's exponents multiplied (`Hz^(1/2)` squared
  is `Hz`) and any other unit in parentheses, and `degC`, a difference under an
  exponent, as `K` where the power would leave it alone (the square root of
  `4 degC^2` is `2 K`); its result is of the unit's dimension to the exponent,
  or an error. `sqrt` is the power 1/2.
- **`log10`, `ln` and `exp`** take a value of no dimension, of unit `1`, `%`,
  `ppm` or, as like units cancel since the proposal's step 5, a ratio of like
  units, `V/V` or `F/F`, and give a value in `1`: `log10(q("100 V/V"))` is 2, as
  no rule reads a ratio's spelling, and the conversions to dB are the words that
  name 20 or 10 log10. Their value is a bare number, to a statistic's
  arithmetic, only where their arguments are bare numbers, and a quantity in `1`
  where one is a quantity (spec_format's `estimates::number`, "An expression of
  a Monte Carlo statistic is the estimate's arithmetic, ..."). They refuse a
  value in dB, naming `amplitude_ratio` and `power_ratio`; `abs` keeps its
  argument's unit; `min` and `max` take arguments of one dimension, in the first
  one's unit, of levels too, as every conversion keeps their order, and values
  in dB alone, as `dB` converts to no linear unit.
- **The conversions between a ratio and dB**, by the decibels and ratios
  proposal's step 2, each naming what no unit says, whether the ratio is of
  amplitudes or of powers: `amplitude_db(x)` and `power_db(x)` give the level in
  `dB`, at 20 and 10 log10, of a ratio, a number or a quantity of no dimension
  (`1`, `%`, `ppm`, `V/V`, `mV/V`, `A/A`, `F/F`, `(V/V)*(A/A)`), whatever its
  unit's spelling; `amplitude_ratio(g)` and `power_ratio(g)` give the ratio, in
  `1`, of a value in `dB`. Each scales its argument as the crate converts its
  unit to `dB` (`Conversion::ratio_to_level` beside `plan`), so that
  `amplitude_db` of a gain in `V/V` is to the bit the figure that `V/V` converts
  to, and every spec that moved from a gain held to a limit in dB to its
  conversion records what it did. Nothing checks the choice against the
  argument's unit. Each refuses what it doesn't convert with what does: a value
  in dB to `amplitude_db` (it is one already), a number or a ratio to
  `amplitude_ratio` (a ratio already), a level, which `to()` converts to and
  from its linear unit, and a linear value of another dimension, whose level
  against a reference `to(x, "dBV")` states (the registry's levels of its
  dimension, the first by code point); `to()` of a ratio to `dB`'s, or the other
  way, which fails, names the conversions too. A conversion's value is a
  quantity, never a number, to the estimate's arithmetic
  (`spec_format::estimates::number`), as `to(...)`'s is, so that
  `amplitude_db(2)` keeps its unit; and its unit is fixed, its argument's
  whatever, to the checker's exactness and the runner's sources of a limit's
  unit. A ratio of 0 is -inf dB, and a negative ratio's level is refused, naming
  `abs`; NaN is carried where an evaluation carries what isn't finite
  (`evaluate_allowing_nonfinite`), as every function there carries it, and
  refused elsewhere, as any figure that isn't finite is. A ratio's unit is any
  linear unit of no dimension, `1`, `%`, `V/V`, `A/A` or `F/F`, which are one
  dimension as like units cancel (the proposal's step 5).
- **-inf**, of a value in dB or a level, the level of 0, a ratio's or a
  magnitude's, is the one value that isn't finite that an evaluation gives: a
  conversion to dB or to a level gives it, `amplitude_db(0)` or
  `to(q("0 W"), "dBm")`, and a name of a value in dB or of a level holds it, as
  a derived value, so that it reaches a comparison as it stands and a response
  of no gain fails its check and stops no test. It orders as the least, as a
  comparison, `min`, `max`, `greatest` and `least` take it, and composes as the
  0 that it is: times or over a finite value, or to a positive power, the result
  is -inf still; a quotient by it is a division by 0, refused as a linear one
  is, and so is it to a power of 0 or less, in either evaluation, the one that
  carries what isn't finite for a reduction's members too. So a gain over a dead
  reference's, `amplitude_db(out) / amplitude_db(ref)`, stops where their dB
  subtracted would be +inf, over any floor, which `greatest` would pick. A sum,
  a spread and a statistic take no value in dB or level at all, so step 2's
  refusals of -inf in their members and operands went with them;
  `greatest_to_least_ratio`, the greatest over the least, takes no member that
  isn't finite, -inf neither ("Beside `sum(...)`, ..."). A reduction over
  conditions of each Monte Carlo sample, which fails its group for a member that
  isn't finite, spares -inf of a value in dB or a level where it is `greatest`
  or `least`, which only order it (`is_level_of_zero`), so that a sample's gain
  of none at one point leaves its greatest the other points'. `amplitude_ratio`
  and `power_ratio` refuse a ratio past the doubles' range of a finite value in
  either evaluation, which a reduction's member would otherwise carry as +inf. A
  density of a level, as `dBm/Hz`, takes -inf as a level does,
  `to(q("0 W/Hz"), "dBm/Hz")` of a noise density of none, which compares and
  orders as the least in a value and in a collection alike, though no arithmetic
  takes a density; a slope's, `dB/K`, is no level of 0 and is refused, in either
  evaluation, so that a reduction's member of it, which `least` would take under
  every most, errs instead, across a collection and over the test's conditions
  alike. A node of a value in dB or a level may give -inf, overflowing finite
  operands' too, which is the 0 that their ratio rounds to; +inf and NaN are
  refused. A band about it is refused as one with an infinite edge ("A band
  about a target states its kind by one keyword of `within`, ...").

*Rejected:* a quantity in `dB` as a difference of levels, which adds, scales by
a number and converts to a ratio's unit, as before step 4 (a spec's arithmetic
then meant one thing where a file wrote the field in `V/V` and another in `dB`,
`0.9 * r().min_dc_gain` 90 % of the gain or 0.9 of its dB, the proposal's
confirmed bug); `+` and `-` of values in dB (safe once nothing mixes, and
familiar, but `*` is the cascade whether a figure is in dB or linear, and
refusing `+` costs an error and gives no wrong result); a guard that classified
an expression's dB as a gain or a difference (#305, #389: a rule for every
construct, in the checker and the runner, which two reviews found paths past);
the refusal of a mix in each layer, the evaluator's `to()`, the checker's
comparisons and collections, the runner's and the core's records, apart (each a
path that a rule could miss, where `plan` refusing the conversion closes every
path at once); `gain * level` refused for `level * gain` (a product commutes,
and its result is the same level); a flag on each value saying whether it is a
level or a difference (a file states a unit, not a flag, and a gain in dB is
both readings at once); a ratio, as `V/V`, refused by `log10` (step 4 refused
it, as a number of decibels that no unit marks, its 20 or 10 a factor beside it;
since step 5 a ratio of like units is a number, which `log10` takes as it takes
any, and a refusal by its spelling would read a unit's text); a conversion that
reads its argument's unit, `power_db` refusing `V/V` (`V/V` is to be a spelling
of `1`, as the proposal's "Not proposed" says); -inf dB composed by IEEE
arithmetic (a gain over a dead reference's,
`amplitude_db(out) / amplitude_db(ref)`, their dB subtracted, would be +inf,
over any floor); -inf refused as an operand, as step 2 did until this step (a
cascade of a dead stage would stop where its gain of 0 fails); every value that
isn't finite let through (+inf and NaN would pass or fail as their comparisons
fell); a float exponent of a dimensioned value (its unit needs an exact one, and
`V^0.5` isn't a unit); products and quotients reduced to a named unit (`A*ohm`
to `V`: a choice that an expectation makes, converting to its limit's unit); `1`
kept in a product (`1*V` is `V`, spelled longer).

**A look's column is a second walk of a checked expression, over a plot's rows,
`rows::evaluate_rows` beside `evaluate`, of the same `Checked` tree: the tree
carries whether each node is complex, which a scope's `Units::complex` says of a
name, and one dispatch of each function, `dispatch`, serves both walks, each of
which holds its own domain (proposals/done/looks.md, step 13).** A name gives
the row walk a value that every row reads alike or its rows, real or of an AC
plot complex (`rows::Given`), and a node's rows are its operands' row by row:
complex `+`, `-` and `*` of both parts, a quotient by Smith's method, as numpy
divides, and a whole power by repeated squaring. A complex value is linear: it
combines with linear values alone, converts by a scale alone, as `mV` to `V`,
takes a whole power written as a number, and gives a real one of `abs`, its
magnitude, and of three words that a look's columns alone call, `phase`, in
degrees within -180 and 180, `real` and `imag` (`PARTS`, which `FUNCTIONS`
doesn't list), each of which takes a real linear value as a complex one of no
imaginary part and refuses a value in dB, a level, a compound unit with a
logarithmic part and a temperature in `degC`, which have no parts; every other
function refuses it, `sqrt` before it is lowered to a power, saying to take
`abs(x)`. A row out of an operation's domain is what IEEE arithmetic gives it,
as numpy gives it, where `evaluate` refuses the value; the row walk fails only
where its scope lacks a name or gives one of another length, of another kind or
of a unit that doesn't convert. `evaluate` refuses a complex name, which no
spec's scope gives, so that a spec's evaluation, whose scopes say no name is
complex and whose trees hold no word of `PARTS`, checks and gives what it did,
to the bit: the crate's tests and every spec's pass unchanged. *Rejected:* a
second evaluator of a look's own (two typings of one arithmetic); complex values
in `evaluate` (every spec's evaluation would carry a part that none has);
`phase`, `real` and `imag` in `FUNCTIONS` (a spec would read them); a refusal of
a real linear argument to them (numpy's `angle`, `real` and `imag` take one, and
a column of an operating point is real); an unwrapped phase (it reads along the
axis, which no column does); a refusal of a whole column at its first row out of
a domain (a transient from rest has `0 / 0` at its first row).

## Expectations

**Specs record expectations at declared conditions, or at groups of them.** A
check uses Arrange-Act-Assert code; expectations record values, limits and
margins without aborting at the first failure; an expectation that reads a
reduction over its test's conditions records one measurement a group of them ("A
reduction over a test's conditions is held at each group of the axes that its
expectation keeps, ..."). Its `SpecReport` supports qualification, sweeps and
optimization. *Rejected:* plain assertions (pass/fail alone loses margins);
specs as lists of data-only checks (too weak for conditions, statistics and
functional checks).

**The expectation core is the crate `expectations`, in ledare/spec, which the
runner calls, and spec.py through the extension `ledare.spec._expectations` for
the checks' statistics, and of reports the crates `reports` and `reading`, which
reports.py and reading.py call through `ledare.spec._reports` and
`ledare.spec._reading`, their Python API kept, so that they are its wrappers; it
moved there slice by slice, each keeping every report's bytes, and what moved is
in Rust alone.** The runner of specs as data is Rust from the start, and two
implementations of what an expectation means, Rust's for specs as data and
Python's for the specs not yet ported, would have had to agree to the bit
through the blocks' port; so one implementation served both
(proposals/done/measurements.md, "The runner, in Rust from the start", and step
3, which lists the slices). Since benches and specs are data alone ("A block's
bench and spec are data, ..."), the runner calls the core itself, and of it
Python calls the statistics of Monte Carlo samples, `sigma` and `mean`, each an
`Estimate`, with which the symmetry check calibrates its limits, and the
gradients' sizes, which the offsets tests divide by; what only the Python spec
called went with it, `expect`, `every`, `each`, `expect_true` and the gradients'
reductions, and so did their crossings. Each Python module's crate and extension
stand beside it, and its programs carry them and no other's: spec.py is the
checks' spec library, which every check of a layout that reads a spec's hooks
carries, as the electromigration check's program does, so `_expectations` links
no message of spec_report.proto, and a field of the report reruns no layout and
no check of one (signoff.md, "A report is in a file that only its readers load",
which :spec_report_imports_test holds of `_reports`); and the runner, which
plans simulations and writes reports through reports.py, carries nothing of
reading.py's, so that a change to how reports are read reruns no planning
(:reading_imports_test). A ported piece kept its Python's API, as the layout's
do (layout_library.md, "A ported piece's Python holds its Rust value and keeps
its API, ..."), so that no spec and no test of one changed through the port:
what Python called from outside the code that moved stayed, as a wrapper, and
what only that code called went with it; a test of an internal that moved moved
to Rust beside the crate. What crosses is the messages that the runner holds as
they are: a measurement as `ledare.Measurement`'s bytes; a statistic's samples
as `ledare.Quantity`'s; a report as `ledare.SpecReport`'s both ways, and its
text as a str; and of the words in which the spec test and the tables describe a
report, a report, a measurement, a limit, a condition and a mismatch as their
bytes, what a target lists as pairs, the words as strs, and the spec test's
summary through the caller's `print`, a line as it is made, so that what it
printed before a line that fails stays printed. Until the Python spec went, an
expectation's value and its limit's bounds crossed as quantities, a statistic as
the crate's `ledare.Statistic` (expectations.proto), several values (`every`,
`each`) as the crate's own values, each key as its name, and of gradients a
measurement's values at the cases and a sensitivity's figures as floats.
spec.py's `Estimate` stays a frozen dataclass of plain values, whose equality,
hash and helpers are the dataclass's, a NaN among its fields too: its arithmetic
is the crate's alone, on the crate's value of its fields, which each operation
makes and whose result's fields it takes back, keeping each of its own that the
operation left as it was, as `dataclasses.replace` did (layout_library.md, "A
value type's data may be in both languages, ..."), at 2 to 4 us an operation, a
NaN that it computes again to the same bits kept too, so that `{e, e * 1.0}` of
an estimate with a NaN holds one where spec.py's held two; the crate's value
held, as tech.py's `Tech` holds the layout's, made a NaN's estimate unequal to
itself, as each read of a field was a new float. A report that Python changed in
place takes the crate's in place, `ParseFromString`, so that a part of it that a
caller read before is no longer its own. An error is a `ValueError` or a
`TypeError`, or of a quantity quantity.py's `QuantityError`, which spec.py gives
the extension when it makes an estimate, as tech.py gives `TechError`, and of an
estimate's arithmetic a `ZeroDivisionError`, as spec.py raised it; and of the
words, a quantity's the caller's `QuantityError`, and Python's `IndexError` and
`KeyError` where reading.py raised them. The crate computes as spec.py did, to
the bit: IEEE's operations in its order; Python's `min`, which keeps the first
of those that tie and of a NaN and a number the first, where `f64::min` gives
the number; numpy's sum, pairwise in blocks of eight within numpy's default
buffers of 8192 values, which no program of Ledare's changes (`np.setbufsize`),
and `np.std`'s two passes; the portable `hypot`
(`//third_party/cpython:portable_hypot`, CPython 3.12's `math.hypot` algorithm
kept for cross-platform bit-exactness across Linux and macOS, re-exported in
`gradients.rs`), which `//ledare:portable_hypot_rust_test` and
`hypot_cpython_test` hold to the CPython 3.12 test vectors bit by bit, where
Rust's `f64::hypot` is libm's; and in its words, Python's formats, which are one
crate, the layout's `python_format`, which the layout's crates and
`expectations`, `reports` and `reading` read: a float as its formats "g", "f"
and "%" write it, with "+", and a str's lines as `str.splitlines` splits them;
and a float as Ledare's literal, the crate `ledare_literals`, the nearest of the
shortest decimals that read back, a tie to the even digit, where Rust's shortest
form rounds a tie up, spelled as Python's `repr` spells it (layout_library.md,
"Ledare writes floats and names as literals of its own, ..."). Its first slice
holds a limit made from its bounds, a value's margins at it, the bound of a
statistic that it checks, the value nearest failing of several, and a label's
worst measurement (`worst`, `least`); its second a report's summaries and the
one check of a label's units (`summarize`, `unit_problems`, in `reports`) and
the merge of a check's shards (`merge`, in `reading`), in Python's orders of
dicts and of tuples of strs, but for a report's unknown fields, which only a
report of another schema holds: the crate keeps them in their order and compares
two in it, where Python compares them as sets, and writes a varint among them
canonically; its third, recording a measurement: a statement's values, each
quantity checked whole, and what its limit holds; its limit made of quantities,
into whose unit its values convert; and the measurement that it records, but its
test and condition, which spec.py's recording gave and the runner gives; its
fourth, several values in one statement (`every`, `each`): their keys, a
mapping's as spec.py named them, by `str`, and positions, a label's `{}` and two
keys that name one measurement, a limit by key, every key's limit made before
any is recorded, and a functional check's conditions; its fifth, statistics of
Monte Carlo samples: the samples in one unit, `sigma` and `mean` with their
bounds, of scipy's quantiles, which the crate compiles in ("The quantiles that
bound a statistic are scipy's, ..."), and an estimate's arithmetic by kind; its
sixth, gradient sensitivities: a measurement's parts odd in each gradient, in
the cases' order, which gradient_cases.bzl writes for the crate
(netlists_and_simulation.md, "Gradient case order is shared by planning and
reduction"), and their units, a sensitivity's worsts, and the gradients' sizes,
which spec.py reads from the crate; and of its seventh, the reports' text, in
which the runner writes them (`reports`' `text_format`, `reports.text`), as the
pinned protobuf's Python `text_format.MessageToString` writes it, by a writer of
descriptors, buffa's reflection of spec_report.proto's, which the crate compiles
in, so that a field that the report gains needs no code of its own: each spec
check's `<check>_report_text_test` holds every report that a build writes to
Python's text of what it holds, and text_format_python_test the crate to
Python's on random messages of every kind of field; and the spec test's and the
tables' words (`words`, in `reading`): a measurement's value, margin and limit,
a condition, the cap on the supplies, the mismatches and the stress of Ledare's
choosing that a report rests on, what a target leaves unsimulated, what fails a
report and the spec test's summary, in Python's orders of dicts, of sorted strs
and of tuples of strs, and its groups of tuples of floats, -0.0 with 0.0 and no
NaN with another, reading.py reading the files and the arguments and giving the
test's verdict. spec.py refused what wasn't a quantity, naming its Python type,
before the crate checked the statement's quantities, as the runner's checker
does, so that of a statement with two faults, one of them a value or a bound
that isn't a quantity, that one is refused; but of `every`'s values, and of
`each`'s values and limits by key, which spec.py checked key by key, its words
crossed with them, `("refused", words)`, and the crate raises them where spec.py
did, among the statement's other refusals, so that one with two faults names the
one that spec.py named. A slice's MR compared every report and table with its
base's. *Rejected:* a second implementation in Rust for the runner, held to
Python's by tests (each change made twice, and a sample of inputs compared:
proposals/done/rows_in_rust.md, "Not chosen"); the core moved in one MR (too
large to review, and a report that moved couldn't be traced to its cause); a
program on messages run as a subprocess (`expect` was called at every
expectation of a test's process, as layout_library.md rejects a subprocess for a
fine-grained API); a measurement crossing as its fields, plain values (the
runner of data holds `Measurement`s, and the order is theirs); spec.py's
refusals of what isn't a quantity interleaved with the crate's checks of the
quantities, value by value, as spec.py checked them (a crossing for each, to
keep which of two faults of one statement is named); of `every` and `each`,
spec.py's refusals before the crate's checks, as of one value (a statement with
two faults would name another, as `every([True, 2.0])` names its mix of
conditions, and spec.py would count the positions that it names, which the crate
counts); a report's part in `expectations` and `_expectations` (every check of a
layout that carries spec.py would rerun at a field of the report); the merge in
`reports` and `_reports` (every spec check's planning and report actions would
rerun at a change to it); a summary crossing as the report's new summaries and
errors alone, which the Python put in place (the Python would hold what a
summary changes of a report); the core in the crate `quantity` (expectations
aren't units, and the quantities' package depends on no other of Ledare's); a
float's `repr` kept in `expectations` beside the layout's `python_format` (two
crates of Python's formats to keep alike: the words brought it into
`python_format`, which every layout action's program and every check's of a
layout links, and the fill's, DRC's and the sign-off report's, so that they
reran once, where an earlier move would have rerun them at each slice, and until
then the reports' text compiled python_float.rs into `reports` too, as making it
public changed `_expectations.so`); buffa's own text format for the reports'
text (its layout isn't Python's, as an empty message's `{}`, and its floats are
Rust's); a writer of SpecReport's fields one by one (a field that the report
gains would need its own code); Rust's `f64::hypot` for a sensitivity's worsts
(libm's, whose bits differ from CPython's `math.hypot` for 312,895 of 2,000,000
random pairs on macOS); the gradients' sizes passed with each reduction
(planning and reduction would each hold them).

**A test holds several values to one limit by stating it of every one of them
(`worst`), and the limit picks the one that the report records while keeping
every member's value.** A requirement that every cycle decides in time, or that
every code's spread is within a budget, bounds each of the values, and which of
them is the worst is the limit's: the largest under `at_most`, the smallest
under `at_least`, the one nearest an end under a range. So an expectation's
value is `worst(...)` of a path across a collection, a map's named by its keys
and a list's by their positions in the whole list
(`worst(cycles.cycles[1:].energy)`), and it records the one with the least
margin, a value that isn't a number before any, with its key, how many there
are, and every member's key and value in `Measurement.unit` — and for a
statistic of Monte Carlo samples, its point estimate alongside its bound towards
the limit — in the runner's order of the keys (`Measurement.every`,
`Every.members`), so that the report is the one source of truth for readers that
show the spread across members while the runner's messages and the datasheet
keep showing the judged member (`the worst of 8, at [3]`); the members' keys are
unique, and the crate refuses two values under one key. Statistics of Monte
Carlo samples are each checked by their bound, and `is_true` takes `worst` of
conditions. Where a requirement instead bounds a collection's greatest value,
least value, peak-to-peak spread or greatest-to-least ratio as a single figure
of its own, `greatest(...)`, `least(...)` and `peak_to_peak(...)`
(proposals/done/spec_reductions.md, step 3) and `greatest_to_least_ratio(...)`
(proposals/done/decibels_and_ratios.md, step 6) reduce the collection and record
the member or members that set the figure in `Measurement.collection_reduction`
(`CollectionReduction`, shared with condition reductions in step 5), while
`worst(...)` continues to hold every member to the limit and record
`Measurement.every`. How a test reduces a measurement's values is the spec's,
not the bench's: a measurement returns them, such as each clock cycle's
decision, and the test states which of them a requirement covers, such as the
cycles after the first (the user's decision of 2026-11-16). *Rejected:*
reductions in a bench's result, a comparator's worst decision time beside its
cycles (its type would grow a field for each test's choice, two for two tests
that reduce the same values differently, and a measurement shared between blocks
would carry them all); `max` and `min` in the test (each states by hand the
direction that its limit already states, and the report loses which value it
was); the worst by the estimate, or by the value before its bound (a statistic
of fewer samples can be nearer failing with a smaller estimate); a measurement
of each value, `each` (a requirement that covers the values alike would be as
many rows of the report and the tables); a view computing the members again from
the samples (a second evaluation of the expression that could drift from the
check's).

**Values that the report names apart are expectations of `each`, a measurement a
key, never a loop of expectations.** A requirement on each output's ratio, each
code's current or each node's recovery names each value in the report and the
tables, `ratio_outa` to `ratio_outd`, which reports, sweeps and optimizers track
by label. So an expectation's value is `each(...)`, named by the map's keys or
by positions as `worst`'s are, with a label that names each by its key in `{}`
(`"ratio_{}"`), and a limit that is a quantity, the same for every key, or
`each(...)`, one to each key, the values' own keys or positions, matched to them
by their names, as the label names them, as each output's weight is
(`within(ratios, weights, relative = tolerance)`). Every key's limit is made,
and its value converted into the limit's unit, before any is recorded, so that
one that can't be, as an empty range, refuses the statement whole. A key's value
may be several (`worst`), as the CDAC's DNL and INL are at every code. One
statement then states one requirement, as a document's row would, and a test's
measurements come out grouped by label rather than by key, an order that no
reader depends on. *Rejected:* a `for` loop of expectations (its statements are
code that a document can't state, and the loop hides that they are one
requirement); a label made by a function of the key (a document can't hold a
function, where a template reads as the label that it makes); one measurement of
all the values, `worst` (the report would lose each value's margin); a limit's
keys matched to the values' by Python's `==`, as spec.py matched them until the
expectation core took them (proposals/done/measurements.md, step 3, slice 4: the
runner of data names a key by a string, so a limit keyed by 1.0 of the position
1 would be one runner's and not the other's, and keys of two types named alike,
`"1"` and 1, were refused in words that named both `['1']`).

**A spec reduces a figure along four kinds of axis, each by a closed set of
words: a result's collection by `sum`, `greatest`, `least`, `peak_to_peak` and
`greatest_to_least_ratio`, which `each` and `worst` hold unreduced; Monte Carlo
samples by `sigma` and `mean`; a gradient's cases by its two sensitivities; and
a test's conditions by `greatest`, `least`, `peak_to_peak` and
`greatest_to_least_ratio` with the axes that they collapse written, `over`, and
those that they keep, `per`, unless they keep none; what the table leaves out is
refused, and what needs an algorithm is a measurement type's
(proposals/done/spec_reductions.md, "The model"; the spread by ratio of
proposals/done/decibels_and_ratios.md, step 6, an entry of the table's row).** A
downstream comparator's contract bounds its kickback's input-dependent part, the
most less the least over its inputs, and its request proposed one word,
`spread(value, over = "common_mode")`; the proposal answers the class instead, a
declared set of a test's points reduced to a figure, with a verdict that names
the points that set it, so that another block's other reduction is an entry of
the table, which takes the grammar and the record of the others of its row, and
not a word more. A figure is a table, a value at each point of the axes that it
varies over, and an expectation holds its value at every point that its
reductions leave. The table leaves out a sum or a mean over conditions, as
corners are no population ("A reduction over a test's conditions is
`greatest(...)`, ..."), a range over samples, whose spread is `sigma`'s to
estimate, and a reduction over conditions of a gradient's cases; a fit, a
spectrum or a crossing stays a type's figure. A collection keeps its positions,
slices and keys; the conditions have none, a subset of them being stated as a
test's `conditions`, and nothing selects by a figure's value. One rule decides
the defaults: what is implicit may only make a check stricter, and what can
weaken it is written. Holding a figure at every point is strict, and combining
points can hide one, so every reduction is a word in the file, and a reduction
over conditions names every axis that its argument varies over, those that it
collapses in `over` and those that it keeps in `per`, which it leaves out only
where it keeps none, one value of the whole test, which says that too. A test's
conditions are part of what its spec states, which a review reads as it reads a
limit; a test that writes none runs at the nominal condition alone, which has no
axis to reduce over. A reduction over conditions reads a figure at each
condition, of no collection, statistic or gradient's cases, and a derived value
holds at most one reduction, so that a second reduction reads a derived value
that the first gave ("A test's intermediate figures are
`derived = [name := expression, ...]` ..."), and a statistic of samples is the
last, of a reduction of each sample ("A statistic reads a derived value of each
sample, ..."); an expectation keeps the forms that it had before derived values,
a collection's reduction of a gradient sensitivity,
`greatest(threshold_sensitivity(shifts.levels))`, and arithmetic of two
sensitivities among them. *Rejected:* one word for the request,
`variation(value, over = [...])` (it closes one request and adds one more
pairing of a reduction with what it reduces, with a record of its own);
reductions nested in one expression,
`peak_to_peak(greatest(abs(x)), over = ...)` (read inside out, its first step
neither named nor typed apart), a chain of methods,
`x.abs().greatest().peak_to_peak(...)` (no place in a format without methods,
which reserves no field's name), or a list of steps beside the value,
`reduce = [...]` (it can't write the StrongARM's `abs(mean(offsets.offset))`);
groups of unlike points under one label, allowed or allowed where a word says so
(a spread of 24 inputs and one of three are two claims, which a spec states as
two tests); a statement of what a requirement covers, the ends that a
reduction's axis must include (a test's conditions state them); a collection
held without a word, `each` and `worst` left out and the label's `{}` deciding
which (the word tells a reader that an expectation holds several values, which a
path such as `headroom.voltages` doesn't, and a label is easier to get wrong
than a word); a form that records a figure without a limit (a reduction records
its members, so a table of them needs none); reductions along an order or over
an existence, that a figure rises along an axis or that some point meets several
limits (each is an algorithm, which a type holds where it drives the stimulus);
SQL as the spec's language, whose model this is, `derived` a `WITH`, the kept
axes a `GROUP BY` and a reduction an aggregate (it has no units or kinds, a join
drops the rows that don't match and a check of an empty result passes where a
group is held to its plan, an aggregate gives a number where `sigma` gives an
estimate with its bound, and it promises no order of a sum's steps, which a
report's bytes depend on); a reduction in a type's result, a `kickback_range`
(reductions are the spec's, "A test holds several values to one limit ...", and
no type sweeps the temperature or the supply).

**A measurement's figures reach the core as quantities (`ledare.Quantity`), each
held to a limit that is a quantity in the unit that the spec states, into which
the core converts the value, compares it and records it; the core takes nothing
else, and a functional check is `is_true(...)`'s.** Specs and benches are to
become data, and a figure's unit was stated where nothing checked it: in its
result's comment ("in seconds"), in `expect`'s unit string, and in the
requirement's field (`.seconds`); the unit messages of commit d41834859, a
message for each quantity, hold neither compound units nor dB
(proposals/done/units.md, "Why"). So a test gives the core its measurement's
quantity, `gain` in V/V, with no unit, and a limit that is a quantity, as a
requirement's `{ value: 40 unit: "dB" }`: the value is converted into the
limit's unit, compared there and recorded in it, the measurement's `unit` the
limit's, so that its report says what the requirement says and a requirement's
30 stays exactly 30 (the user's decision of 2026-11-18). A value of another
dimension than its limit raises, as does a value or a limit that is a number, 0
too, or a message that isn't a quantity, and a unit beside the value, as a
number's unit string was, each naming what to write instead
(proposals/done/units.md, step 3, which removed the old forms outright, as the
user decided on 2026-11-18); so does a range whose bounds are of two kinds or
don't convert into each other, which converts its upper bound into its lower
bound's unit, and a band of a kind that its target doesn't take or a tolerance
that the band doesn't take about it ("A band about a target states its kind,
..."). A label is recorded in one unit ("A label is recorded in one unit, ...");
a check's conditions run in shards of their own, so the spec test fails a label
that they record in two units or hold to limits typed in two
(`reports.unit_problems`), as its worst and the tables compare them, and a run
in one process, as a sweep's, records it as its test's error and drops its
summary (`reports.summarize`). What a spec computes is an expression, whose
units the format combines, `0.95 * condition().vdd`, where a Python spec made a
quantity of it by hand, unchecked, as no arithmetic on quantities was added (the
user's decision of 2026-11-16). The framework gives the units of what it
derives: a statistic's are its samples' ("Monte Carlo statistics"), and a
gradient sensitivity's are its values' differences over the gradient's,
`V/(V/m)` and `V/(%/mm)` of an offset, which the library combines as expressions
(`quotient`), never as values; the gradients' sensitivities take quantities
alone, in their normative unit unless the spec names another. `worst` and `each`
take quantities, each value converted into its limit's unit, a key's own where a
mapping gives one, and `worst` conditions, which `is_true` takes;
`holds = "SUPPLY_WIRING"` takes a quantity of a voltage's dimension, read in V.
A functional check, `is_true(...)`, records 1 or 0 of no unit, held to at least
1, the one measurement that isn't a quantity's. *Rejected:* the limit converted
into the value's unit (a requirement's 30 dB would be recorded as 31.62 V/V,
which no document states); a message for each quantity (proposals/done/units.md,
"Rejected"); units carried through arithmetic by Python quantity objects (specs
and benches are to become data, whose expressions are where units will be
checked, so the Python would be replaced); unit strings (unchecked, beside the
requirement's typed field); 0 as a number for any quantity (0 °C isn't no
temperature); the old forms kept as a shorthand for a quantity (a compatibility
layer, which would stay; proposals/done/units.md, "Rejected"); a functional
check as a quantity in `1` (every report of one would change, and a condition
has no unit).

**A band about a target states its kind by one keyword of `within`,
`absolute = ...`, `relative = ...` or `factor = ...`; the target's kind decides
which it takes, the value converts into the target's unit and is recorded in it,
a tolerance converts within its kind into the unit that the band reads it in,
and the band's domain is held before the band is formed
(proposals/done/decibels_and_ratios.md, "A band about a target says its kind",
step 1).** `within(value, target, tolerance)` and
`within_relative(value, target, fraction)` differed by a suffix, and about a
target that is a number their third arguments looked alike: leaving the suffix
out turned a relative tolerance of 2 % into an absolute one of 0.02, which only
the mismatch of a target in `A/A` and a fraction in `1` caught, by accident. Now
`within` takes exactly one keyword, and neither `within_relative` nor a
tolerance by position remains (format.proto's `Tolerance.by`, a oneof; the
reader refuses none, two and a third positional argument, and the structure a
model that states none). `absolute` is the target less to the target plus a
tolerance in any unit of the target's differences that converts into it, `K` of
`degC`'s; `relative` the same of a fraction of the target's magnitude, a number
or a quantity of dimension `1`, so that a negative target's band is as wide as a
positive one's; and `factor` the target over a factor to the target times it, a
number or a quantity of dimension `1`, or about a target in dB or a level the
target less to the target plus a factor in dB, the band that "within 0.05 dB"
means (`limits::absolute`, `relative`, `factor`). A linear target takes any of
the three; a target in dB or a level, `factor` alone; a temperature in `degC`,
`absolute` alone, as a ratio of temperatures in `degC` depends on where their
zero is; and a compound unit with a logarithmic part, a slope as `dB/K` or a
density as `dB/Hz` or `dBm/Hz`, none, as a value or as a target, as `dB/Hz` may
be a noise density or a filter's slope and the unit names no tolerance:
`between`, of two written bounds, holds one. A tolerance in dB about a linear
target is refused, saying to hold the value and its target in dB, not to convert
the tolerance: as an amount, 0.05 dB is no factor of 1.0058. Before a band is
formed, an absolute tolerance and a fraction are finite and not negative, a
linear factor finite and at least 1 and one in dB finite and at least 0 dB, and
a factor's target finite, and positive where it is linear: about −∞ dB, a gain
of none, both edges would be −∞ and a response of no gain would pass; and a band
whose edge comes out infinite is refused. A range's upper bound converts into
its lower bound's unit within its kind, in which the range is recorded, and
units of two kinds, or that no unit relates, as `dB/Hz` and `dB/kHz`, are
refused (`quantity::convert` relates no densities of dB over different units).
The rules of a limit's units are one crate, `bounds` (ledare/spec/bounds.rs),
which the checker, planning (limit_units.rs) and the core (recording.rs,
`band_limit` and `range_limit`, which the view's `stated_limit` calls too) call,
so that the three refuse alike and in one wording; the checker holds a
tolerance's unit to them where it knows the target's and the tolerance's units
exactly, its dimension else, that of the target's differences or, but of `degC`,
of the target, as a difference of levels may give, the target's and not the
value's, as the run reads the tolerance in the target's unit; and a band to its
target's kind where it types the target as a level, `degC` or a compound unit. A
linear factor's band whose lower edge rounds to 0 about a positive target is
refused, as it would accept a value of none. A gain in `V/V` about a target in
dB is refused, as `dB` converts to no linear unit; the RC low-pass's passband
converts its gain itself, `amplitude_db(response.gain)`. *Rejected:* a tolerance
by position kept beside the keywords (its default would be one of three
meanings, the mistake that the suffix made); the rules in each of the checker
and the core (two wordings, which drifted before); a factor in dB about a linear
target converted into a linear factor (a dB's factor needs an amplitude's or a
power's, which step 2's conversions name); a factor's band about a target in dB
computed as a ratio of linear values (the same band, in the target's unit, where
the margin is in dB); a band of any kind about a compound logarithmic unit with
a rule that tells a density from a slope (no block states one, and `between`
holds it).

**A label is recorded in one unit: the unit that its records take where they
take one, and, where they take units that differ within a kind but are held to
limits that the checker types in one, that typed unit, into which the report
converts every record where it assembles the label's records and again where a
check's shards merge; each measurement records the checker's unit
(`Measurement.typed_unit`), and a label whose records the checker types in two
units is refused, by the checker where it knows the labels and by the report
where it assembles them (proposals/done/decibels_and_ratios.md, "What a report
keeps", step 1).** A report refused a label that two conditions recorded in two
units, so that an axis written `500 mV` and `1 V`, two requirements that a file
spells in `mV` and in `V`, or a table whose cases it so spells decided whether a
report was accepted, though a file's spelling changes no meaning. The checker's
unit is the spec's own text and depends on no file: a field's declared unit, a
unit written in the spec, an axis's first written value's, a table's or a keyed
dict's first case's, of the limit's first bound, the bound of `at_least` and
`at_most`, the lower of `between` and the target of `within`
(`spec_format::check_typed`, `TypedLimits`, of the first typing, which the
runner's loading keeps and the evaluation stamps on each record). Every summary
passes through the conversion (`summaries::label_units` and `into_unit`, in
`summarize`), and so does a merge, of all its shards' records and summaries'
worsts before it combines them (`merges::merge`), so that a merge records what a
whole run does however its shards came: a record's value, its limit's bounds,
its statistic's estimate and every member's figures convert, and its margin as
the difference that it is; its verdict and its relative margin are its
expectation's, as a conversion is how a record is shown and never what it
judged, so that a value within a rounding of an edge in one unit keeps the
verdict that its expectation gave it, and the label's counts and worst stay its
records'. A label whose records agree keeps their unit, as before, so a
requirement stated in `mV` for a field of `V` records in `mV`; a shard alone
records a label as its own records give it, and so does a key of `each(...)`
that some conditions lack where its records take one, even after a whole merge,
so that the recorded unit can differ from what a decision of the whole test
would record, as proposals/done/decibels_and_ratios.md's "What a report keeps"
has it, while no verdict and no report's acceptance does. Two expectations may
share a label where the checker types their limits in one unit, and are refused
where it doesn't, however a file spells them: the checker refuses them where it
knows the labels, by its first typing alone, as a retyping at an axis's other
written units checks the expressions and their bounds and not the unit that the
run records; where only a run's results show that two share one, as a key of
`each(...)` that a measurement names beside a label written out, the report
does, as each record carries its typed unit (`reports.unit_problems`). Records
of two kinds, as `V/V` and `dB`, are refused, as they were. A merge holds its
shards' summaries' worsts to these rules as it holds their measurements, before
it combines any counts or chooses a worst (`summaries::refusals`), so that
shards that hold a label's summary alone, typed in `dBm` and in `dBW`, are
refused as their measurements would be. *Rejected:* a decision of the whole test
before anything simulates, which the report action took from planning's
resolution of each limit's unit at every condition (planning reads no table's
case and no keyed dict's entry, so that a table's file spelling still decided,
and only the run shows a key of `each(...)` that names another expectation's
label, so that it needed the conversion where records are assembled beside it:
two mechanisms, where this one covers both); always the checker's unit (every
report of a requirement stated in `mV` for a field of `V` would move to `V`);
two expectations of one label refused by their run's units alone (a file's
spelling would decide whether a report is accepted); the label typed by every
retyping of an axis (a label that limits of one typing share would be refused at
a typing that the run never records).

**A measurement type returns each figure of its result as a quantity in the
exact unit string by which the figure's field states its dimension
(`(ledare.dimension)`), as the framework gives a layout's size, and declares its
result's type, which every extraction checks; a spec makes a quantity only of
what it computes itself.** A figure's unit is stated in its result's schema and
held to it when the type returns, rather than restated by every spec or left
unknown to the spec checker until after every simulation runs. A measurement
type's result is a message whose figures are quantities, of its block's proto,
as the double tail's `Cycles` was before its port: a list a repeated field, a
dict a map, and arrays that it computes with stay numbers, a message's repeated
doubles, their unit in the field's comment. A type declares its result's class
(`MeasurementType.result`), and the rule is enforced in two places: in the
type's program (ledare/spec/measurements/program.py, `_checked`, calling
`quantity.check_result`) both before `extract` answers — giving the type's
author the diagnostic right at extraction in the program's own terms — and
before `show` runs, keeping `program.py` self-consistent for direct protocol
callers; and at the runner's shared extraction boundary before any decoded
result reaches evaluation, verification `show` requests, or the spec view
(ledare/spec/runner/figures.rs, `Extracted::new` / `decode_result`, shared with
ledare/view/spec/figure_requests.rs and ledare/view/spec/results.rs), so that
custom protocol executables supplied through `LedareMeasurementInfo` without
`program.py` and replayed `--extracted` files are held to the call's declared
result message (`Description.result`) and to every field's exact unit alike.
Both checks enforce the same contract on every visited message: the result is of
the declared message type, decodes cleanly, and reaches no message with an
extension range; every declared `ledare.Quantity` field (singular, repeated, or
map value — including unset fields and empty collections) has a valid
`(ledare.dimension)` option; and every present quantity (across singular fields,
nested messages, repeated fields, and maps recursively) has both its value and
its unit, with its unit string equal to its field's `(ledare.dimension)` by
plain string equality (matching how `recording.rs` and the checker compare
units; a field of `"any"` still takes any valid unit, levels included, and no
check can type it; a figure that the type can't find is left unset). Calls whose
extraction fails validation never produce a `Show` request in
`figure_requests.rs`, and `results.rs` keeps a figure only for a call that has a
matching, successfully decoded extraction (dropping figures when an extraction
is refused or missing, and refusing duplicate extraction IDs with the same
`"{id} is extracted twice"` error as `Extracted::new`), leaving valid sibling
calls unaffected. Because `quantity::check_result_dimension` forbids a level,
alone or of a density, as a result field's dimension, no result field that
states a dimension returns a level; a spec that holds a figure as a level states
its limit in the level, into which the expectation converts the value. The
type's description refuses such a result where it is made (`program.py`'s
`describe`) and where it is read (`spec_format`'s `from_description` and
`Schema::new`, `check_result_dimensions`), so that the type plans and simulates
nothing, and extraction holds each result again, a replayed one's too.
Requirements, parameters and PDK files keep the ordinary rule
(`quantity::of_dimension`, of the field's kind and dimension), whose fields may
state a level. The proto lint (`quantity_dimensions`) takes a level as any
field's dimension: it reads protos without the types that name them, and only a
type's program names its result. A result that isn't what its type declares, or
has a quantity in another unit than its field states (even of the same
dimension), is refused with a `ProtocolError` or `QuantityError` (or a per-call
refusal at the runner's boundary, where the first failed extraction is recorded
as the test case's error): a result of another message type naming both types,
and a quantity naming the measure or the type and the field's path and, where
its unit is one of the field's dimension, both units and what to change (return
it in the stated unit, or state the returned unit as the field's
`(ledare.dimension)`; for a level, return the field's linear unit and state the
limit in the level), which fails the test's case at that condition before the
test runs, where it failed at `expect`, after its pool, or passed where a limit
shared the wrong dimension. Downstream types that returned another unit of their
field's dimension now fail at extraction and at the runner's boundary with that
message; in this repository, only `gain.proto`'s `phase_margin` differed
(`"rad"` vs returned `"deg"`, updated to `"deg"`). A check costs about 1 us a
quantity and 5 us a message, against simulations of seconds. Python benches
declared their results alike until step 8 of proposals/done/measurement_api.md
deleted them: `@measurement` required `result=`, a message class or
`dimension("V")`, a `Quantity` of a dimension, which `MeasurementCall.read`
checked as it read each result (`ResultError`). The sign-off's own measurements,
whose results are waveforms and per-device figures that a check computes with
rather than figures that a spec holds, declare messages too: of the package that
owns the measurement, as signoff/channels.proto's `ActivityChannels`, or the
state message of its last stage where that holds the result, as the
electromigration check's `DcTerminalsState` and the symmetry check's
`CalibrationState`, which their readings programs read in Rust
(ledare/signoff/measure). When those readings were Python, converting a period's
arrays to repeated doubles and back cost about 20 ns a double each way under
upb, filled from `tolist()` and read by `np.fromiter`: reading one of the double
tail's activities at a condition, 120 waveforms of 419 times, took 3.1 rather
than 1.9 ms, about half a second of its electromigration check's 12 s and its
voltage check's 5 s, at 75 conditions. A spec's expressions read results as they
are, and a limit that it computes is an expression, whose units the format
combines, `0.95 * condition().vdd`, where a Python spec made a quantity of it by
hand; the format's checker reads a result's schema and types each quantity
figure in its exact stated unit. *Rejected:* a second option, `(ledare.unit)`,
beside `(ledare.dimension)` (every type in the repository already returns one
fixed unit per field and all but one already returned the stated one, a level's
dimension can't be read from its unit because `dB` is of any ratio, and every
reader of the option would learn a second one); the unit carried in the type's
`Description`, found by running the type (a description is made before anything
simulates); the unit at the expectation (proposals/done/units.md's interim,
which left each spec to restate it); dataclass results, with a dimension in each
field's metadata (a second schema beside the proto's, which ty and the data
format can't read); `result` optional, with a test that scans the source tree's
Python for the measurements that omit it (a view of every .py file that reruns
on any edit, a test that passes whatever it finds, and an omission that reads as
no one's choice); a declaration that checks nothing, `UNDECLARED`, kept for the
sign-off's results that no spec reads (each reading of them would go unchecked,
and a type that only the Python states is one that a bench as data can't give);
the sign-off's arrays as bytes of packed doubles (a schema that doesn't say what
they are, for a cost that repeated doubles keep small); the sign-off's devices
as a repeated entry each, in the order in which the reader found them (a list of
what is a dict by name, for an order that no reader needs); declarations of a
list of quantities or a dict of messages (forms that a message's repeated fields
and maps hold); the check where the core reads a figure (only what a test reads,
after it starts); the check in the Python check's catalog alone (a bench's tests
read through the bench).

**A measurement type's result has no extensions.** Neither the result message
nor any message reachable through its fields (singular, repeated, or map values)
may declare an extension range; state every figure as a field of the result's
message. No measurement result in the repository declares or uses extensions,
and specs, reports, sweeps, and `Returned` have no syntax or representation to
read protobuf extensions on a result. Forbidding extension ranges on result
schemas keeps the unit contract complete over every declared field without
needing every `Description` to bundle extension descriptors or requiring
producers and runners to share identical extension registries, while leaving
ordinary unknown wire fields untouched. Parameters, requirements, and PDK
messages are unaffected: they keep their extensions and `quantity.check` keeps
visiting them. The rule is enforced in three places: in `program.py`
(`describe`, at `--describe` build time, and `_checked`, on `extract` and
`show`, leaving parameters free to declare extension ranges); in `spec_format`
(`MeasurementType::from_description` and `Schema::new`, via
`check_result_no_extension_ranges`) before anything simulates; and in the
runner's shared extraction decoder (`ledare/spec/runner/figures.rs`,
`decode_result`, cached per `MessageIndex` and shared with `figure_requests.rs`
and `results.rs`), covering custom protocol executables and replayed
`--extracted` files. *Rejected:* carrying extension descriptors into every
measurement description and refusing unresolved fields that fall in an extension
range (extra descriptor plumbing and cross-pool fragility for a feature no
measurement result uses and no spec consumer can read).

**A spec reads a result's map in an order that it states, never in the map's
own, wherever the order reaches a report.** A dict of figures becomes a `map` of
its result's message, as the resistor-load preamplifier's `Headroom` and
`Recovery` hold theirs by node. A protobuf map has no order, and upb's iterates
in an order that differs from one process to the next (its hash seed moves with
ASLR), so `each(headroom.voltages)` would record a report's measurements in
another order at every run. So a Python test gives `each` and `every` the map
sorted by key, `dict(sorted(m.items()))`, or, where the block already lists the
keys in an order of its own, as the mirror bank's outputs, which its bench reads
from its circuit, in that list's order. A spec of data states the order by its
form, one rule of `each`'s and `worst`'s forms: a path across a result's map,
`each(headroom.voltages)`, which has no order of its own, reads in its keys'
order, sorted by their code points as Python sorts strs, which is the order of
the Python specs that it replaces (the resistor-load preamplifier's,
proposals/done/measurements.md, step 6); a path across a list, or a range of it,
`each(curve.current_budget)`, `worst(cycles.cycles[1:].decision_time)`, in the
list's own order, by its positions in the whole list; and
`each({"low": low.dc_gain, "high": high.dc_gain})`, a dict written in the file,
in its written order, which its canonical text keeps, as it keeps every dict's,
and in which a Python dict kept the figures that its spec built (the Miller
OTA's, its range's ends, low then high); a block whose keys have an order of
their own states it at its port. *Rejected:* named fields in place of a map (the
proposal's operating point gives its figures by name, and a dict's keys stay
data); a list of keys stated only for the spec to read (a second statement of
the keys beside the map's); sorting in Python's `each` (a Python dict keeps the
order in which a spec builds it, which reports record today); a written dict
sorted too (its writer states its order, which the file shows and the printer
keeps, so a sorted report would read in an order that no file states, and the
Miller OTA's Python spec's insertion order is its reports').

**A margin is the signed distance from the value to the bound that applies,
positive on a pass, in the limit's unit, a difference, in dB of a level and in K
of degC; a relative margin is recorded only where 0 in that unit is no quantity
(`has_true_zero`), and of no factor, a geometric sigma, a measurement that
records none says so (`Measurement.no_relative_margin`), and the worst of a
label's measurements is the one of least relative margin, or of least margin
where any records none.** Pass and fail don't depend on the unit, as every
conversion increases with its value, but margins do: for a range, the bound
nearer in dB isn't always the bound nearer in V/V (proposals/done/units.md,
"Expectations"). A margin is the subtraction, signed zeros as it gives them, so
that a report keeps its bytes, but 0 where the value and the bound are the same
infinity, as a gain of 0 at a bound of -inf dB, where the difference would be
NaN; of a statistic held to a range, the bound checked is the one whose margin,
so scored, is nearer failing, an infinite end too. A range with one infinite end
is relative to its finite end, as the one-sided limit that it is, where half its
infinite width would make every relative margin a zero. A limit of no size, a
bound of 0 or a range of one value, is relative to one of its dimension's
normative unit in its own unit, 1000 of `mV` (`limits::margins_in`,
`recording::normative_one`), where it was relative to 1 in its unit, so that
`at_most` of 1 mV against 0 V and against 0 mV score alike and a prefix reorders
no label's worst. A relative margin is a ratio to the limit, which of a level or
of degC is a ratio to a reference, 0 dBm or 0 °C, not to none of the quantity,
so it is recorded of V, uA, %, LSB and slopes, and not of levels or degC; nor of
a factor, a geometric sigma raised or not, in `1` or `%` too, whose no spread is
1, not 0, by the decibels and ratios proposal's step 7 (`Made`, recording.rs):
such a measurement is marked `no_relative_margin`, explicitly, as an unset
relative margin is one of 0, which proto3 doesn't write, so that every report
kept its bytes. Readers read the mark, never a missing field
(`reports.relative_margin`). A label any of whose measurements is marked is
ranked by margin, which is in its one unit, and the spec test prints its worst's
margin in the unit of its limit's differences, "margin +3.2 dB". One order ranks
every label's measurements, a summary's and a merge's: a margin that isn't a
number before any, -inf too, then one that failed before any that passed, as a
failing -0 and a passing +0 tie, then the least (ledare/spec/order.rs); no
report that a check wrote before held a failing measurement ranked behind a
passing one, so that none changes. A merge's summary is that of all its shards'
measurements (`reading.merge`), as a shard's worst, ranked by relative margin
alone, needn't be the label's where another shard's measurement has none; every
report that a check writes holds its measurements. Of shards that hold only
their summaries, as tables' fixtures do, each shard's counts are combined, and
the worst is the least of theirs where they rank alike, which is exact, as a
label's measurements are all quantities or none (`reports.unit_problems`), so
all marked or none; where they don't, the merge raises rather than guess. A
shard whose measurements of a label are fewer than its summary counts, as of a
report merged from one without them, counts by its summary. Every summary, a
run's, a shard's or a merge's, passes through the one check of a label's units
(`reports.unit_problems`): a label held to limits that the checker types in two
units, or recorded in two units, or as quantities and numbers, has no summary
but its test's error, once, so that a merge of a sweep's report, or of shards
that each record one unit, shows the error, not a pass ("A label is recorded in
one unit, ..."). *Rejected:* a relative margin of a level or of degC (it would
change with the reference: a margin of 3 dB is the same at 40 dB and at 3 dB,
and 10 K the same at 0 °C and at 125 °C); a relative margin of a factor (a
margin of 0.02 under a limit of 1.05 would read as 1.9 % of the limit, where it
is 40 % of the spread that the limit allows); `relative_margin` with presence
(`optional`), which proposals/done/units.md proposed (a number's relative margin
of 0, which no report wrote, would read as none recorded, and a level's margin
of 0 as a relative margin of 0: the mode would be inferred from a missing
field); a relative margin of 0 written as such (every report would gain a line
for each margin of 0, as of each functional check that passes); a merge of the
shards' worsts alone (the one of least margin may be in a shard whose worst was
ranked by relative margin); NaN ranked as -inf (a gain of 0 against a finite
bound in dB, -inf, would tie with one that failed to measure, and the first
would be recorded).

**A test names the passive corners at which it measures, as it names its MOSFET
corners; one that names none measures with typical resistors and capacitors.**
The resistors' and capacitors' corners are a dimension of conditions
(pdks_and_tools.md, "Corners vary MOSFETs only; ..."), which a test takes as it
takes any other, `passive_corners("hh", "ll")` or all five, `passive_corners()`,
multiplied with the rest of its conditions, so that each test chooses where its
measurement can vary, as it chooses its corners, temperatures and supplies; a
test that names none measures at "tt", as one that names no corner measures at
the typical one. `pvt` names none. The electromigration test takes every
combination (signoff.md, "A layout's wires and cuts are held to the PDK's
electromigration limits ..."). A condition's description and its report say its
passive corner where it isn't the typical one. When the dimension came
(proposals/done/electromigration.md, step 8), no spec named it, so that no
spec's results moved: the Miller OTA's checks at SKY130's passive corners stayed
a tool of its own (`sky130_passive_sweep`) until its AC and slewing tests named
all five passive corners (blocks.md, "The Miller OTA's AC and slewing tests name
all five passive corners, ..."). *Rejected:* every test at every passive corner,
or `pvt` with them (five times every spec's simulations, most for blocks whose
figures no resistor or capacitor moves, and a test's conditions chosen for it);
a default chosen by the framework per block (a parameter this important decided
quietly); the passive corners tied to the MOSFET corners (pdks_and_tools.md).

**A supply that a test states is capped at the highest that the PDK's voltage
figures allow, which the report states.** A test's supplies, `supplies(…)` and
`pvt`'s 0.9 to 1.1, are scales of the nominal supply of a condition's class of
devices, `core`. One above the least of that class's figures that a supply
bounds, of either polarity, which the descriptor gives (`SUPPLY_BOUNDED`), the
figure to which the voltage check holds a use's highest supply (signoff.md, "A
block's devices are held to the PDK's voltage figures at its use's supplies,
..."), is simulated at that figure, on any PDK (`Conditions.resolve` and
`supply_cap` in ledare/spec/conditions.py; decided by the user:
proposals/done/signoff.md, decision 3):

- on sky130A at 1.95 V, 1.083 of 1.8 V, beyond which SKY130's models of its core
  devices aren't valid;
- on gf180mcuD at 3.63 V, the gate's figure for its life, which 1.1 of 3.3 V
  meets exactly, so that `pvt` keeps its 1.1.

A stated supply is compared with the figure in volts, the figure's unit. Two
stated supplies that the cap brings to one, both above it or one at it, are one
condition. Each spec check's report states the cap, with the figures' kind and
source, using each limiting figure's own source where it differs from the
hazard's default, each test whose stated supplies it lowers
(`SpecReport.supply_cap.capped`), and each measured bench instance whose own
`at = pvt(supply = ...)` it lowers (`SpecReport.supply_cap.capped_measurements`,
below), and where it lowers any, the spec test's summary, the qualification
table, the sign-off table, a sweep's table and the verification view say so in a
sentence. A use's supplies (`ledare.Lifetime`, "A use states where its chip runs
for its lifetime, ...") are never capped: the electromigration and voltage
checks simulate them as stated, as the voltage check holds them to the figures,
where a use states at most the figure or lists its shortfall. They are a
dimension of their own, `use_supplies(…)`, which `resolve` never caps, where a
test's are `supplies(…)`. *Rejected:* leaving sky130A's voltages unchecked
(SkyWater gives no limit for a device's life, but a result outside its models'
ranges means nothing); capping `pvt` alone (the specs that state their own
supplies would simulate their core devices at 1.98 V); refusing a stated scale
beyond the figure (each spec would state another PDK's tolerance, or its own
cap); a cap of the framework's, a constant in conditions.py or 1.083 in `pvt` (a
figure that the PDK publishes, decided quietly, and wrong on the next PDK); the
figure read by pdk.py's `DeviceClass` (DRC's, LVS's and the extraction's
programs read the descriptor and no spec, so every layout's checks would rerun
for code that they don't run); the use's supplies capped too (the voltage check
would never see a supply beyond the figure, which a use could then neither fail
on nor list); a use's supplies kept uncapped by a keyword of `resolve` at the
call that resolves them (a caller that left it out would cap them without a
word); the cap in each measurement's condition (repeated in every one, where the
report's cap and its tests say which conditions it moved: those at its supply).

**A measurement instance's explicit supply (`at = pvt(supply = ...)`) is capped
at the PDK's voltage limit as a test's supplies are, and each instance that the
cap lowers in a check's tests is reported beside the capped tests
(`SpecReport.supply_cap.capped_measurements`).** An instance's own condition, in
a bench or a look's `altered(..., at = pvt(...))`, would otherwise simulate core
devices beyond the figures that a test's `supplies(...)` are held to. The
planner and the looks resolve an instance's condition through
`conditions::overridden`, which lowers its supply by the cap's own rule
(`SupplyCap::applied`), so the plan, the decks and the looks' tables agree; the
bench view words the condition by the same rule. A supply at or below the cap,
or on a PDK without voltage figures, is left as stated and unreported. A
`CappedMeasurement` names the instance, the tests of the check that measure it,
and its stated scale; the applied scale is the `SupplyCap`'s. *Rejected:* an
explicit supply left uncapped (a bench could simulate outside the models' range
with nothing in its report); refusing a supply above the cap (each bench would
state each PDK's figure, the reason a test's supplies are capped rather than
refused); a field of its own on `SpecReport`, or the applied scale on each
`CappedMeasurement` (the cap would be reported in two places, or `scale`
repeated); every instance above the cap whether a test of the check measures it
or not (it would name instances that `--test`, `unsimulated` or `defers_layout`
left out, as `CappedTest` doesn't).

**A spec check's report names the mismatches of Ledare's choosing that its Monte
Carlo tests rest on, and those that the block declines or gives its own figure
for, each with its tests, in the words of how far to trust it; and the spec
test, the qualification table, which marks each such test's rows, a sweep's
table and record, and the sign-off table's spec line say so (decided by the
user, 2026-10-31: every result that rests on an estimate names it, and how far
to trust it, and what the block declines or overrides,
proposals/done/estimates.md, "Summary"; a qualification table's mark, its
decision 3).** A statistic of Monte Carlo samples rests on what their netlists
deal, and no report said what that was, though some of it is Ledare's: an
estimate of a mismatch that the PDK's models don't draw (pdks_and_tools.md,
"Estimates"), as of gf180mcuD's `poly_high`, and a mismatch that Ledare reads
from the PDK's documented matching, as the MIM capacitor's there
(ledare/toolbox/ngspice/docs/decisions.md, "A cell whose models draw no mismatch
gets one from the PDK's documented matching, or, ..."). The netlist's dealer
keeps which it dealt units of, and the compile program records them of each
simulation in its stage's index (`Located.estimates` and `added`), so that each
shard's report reads them from the whole plan, alike, as the cap's (the runner's
`record_chosen`, ledare/spec/runner/report.rs). `SpecReport.chosen` gives each,
an estimate with its phrase, its firmness and its basis's kind in the results'
words, its source and what the PDK publishes of it, and each with its class, its
cell, its coefficient and the tests whose samples dealt a unit of it. The spec
test's summary, the qualification table and a sweep's table say each in a
sentence (`describe_chosen` in ledare/spec/reading.py): "On gf180mcuD, the Monte
Carlo tests' samples vary `poly_high` by Ledare's estimated resistor mismatch,
3.47 % µm (another PDK's figure: SKY130's res_high_po and res_xhigh_po), as
<what
the PDK publishes of it>: offset." The qualification table marks each row of
such a test, "offset†", the sentence its note after the table; the sign-off
table's spec line says it after its rating, "Spec: OK, with Ledare's estimated
resistor mismatch", and in its result; and a sweep's record carries each
variant's reports. A result that rests on one is held as any other
(proposals/done/estimates.md, decision 4). An estimate that the block declines,
or gives its own figure for (blocks.md, "A block declines one of Ledare's
estimates ..."), is in `chosen` too, `declined` or with its figure,
`own_percent_um`, and the tests whose samples left its cell's units at their
nominal values, or dealt them by the block's figure, which the netlist's dealer
keeps, so that a row that would rest on it but for the decline is marked too;
one that nothing rests on is there with no test, so that the spec test refuses
it (`reading.estimate_problems`), as it refuses an override that is the
estimate's own figure, which the exceptions' extraction can't refuse, as
`ESTIMATES` holds no figures. The sentences say so, "... leave `poly_high` at
nominal, declining Ledare's estimated resistor mismatch, ...: offset. Its
exceptions file declines it: <why>.", "... vary `poly_high` by the block's own
resistor mismatch, 2.5 % µm, in place of Ledare's estimate, ...", with the
reason from the exceptions file, which the spec test and the tables get from the
extraction's file of the reasons and the reports don't carry; of a sweep's
file's decline or override, which has none, "The sweep's file declines it.". An
extracted netlist's report records each of Ledare's estimates of a finger's
stress likewise (`SpecReport.stressed`, `record_stressed`), with how many of its
fingers it shifts, or would, and what the block declines or scales of it, its
scale in place of `own_percent_um`, and what the check's sessions simulated of
it, as the netlister wrote them and the plan carries them
(`record_netlisted_stress`), and as ngspice simulated it, which each session
read back from ngspice's state (`record_read_back`;
ledare/toolbox/ngspice/docs/decisions.md, "Ledare's estimate of a PDK's
diffusion's stress is written into ..."), so that the spec test refuses a
decline or a scale that no finger rests on, a scale of 1, the estimate's own, a
session that simulates an extracted MOSFET at another scale than the choice
gives, a session that read nothing back, and a finger that ngspice simulated
otherwise than the estimate gives at the choice, and the spec test, a sweep's
table and the sign-off table's spec line say each with its reason
(`describe_stressed`); a schematic's records none, as its fingers have no SA and
SB. *Rejected* (decision 3): a sentence after the table alone (a reader of one
row wouldn't see it); a column of each figure without the estimate (twice the
Monte Carlo work, and the table a comparison); the estimate's name in the row's
test (it changes what a row names, which `known_violations`' items copy); which
tests rest on one found from the circuit when the report is written (a bench's
own devices, and which samples deal a unit, only the netlists know);
estimates.proto's enums in the report (every spec check's program imports
spec_report.proto, so that an edit of estimates.proto would rerun every planning
action; the report holds the words that its readers print).

## Benches

**A bench holds its fixtures, its preparations and its readers apart: a fixture
is a method that builds a testbench from the bench's configuration and its own
arguments, a preparation names fixtures and their analyses, a reader, whose
`self` is annotated `object`, reads only its measurement's parameters and its
data, and the bench binds every parameter that its configuration fixes, which a
spec never states.** Step 5 of proposals/done/measurements.md ports each bench
into a fixture file and measurement types, programs that receive only their
parameters and their data, so each layer of a bench is written as it will be
ported (step 4 there):

- *The bench's class* holds its configuration alone: the DUT, the condition and
  the values that its constructor takes, which its spec's factory computes from
  the block's parameters and requirements and the condition, as the OTA's bias
  current, common mode and load. It holds no other state, no result and no value
  derived for a reader, and only its fixtures, its preparations and its call
  builders read it.
- *A fixture* is a method, `<name>_testbench(...)` or a name that the spec's
  hooks already call (the inverter's `cycling`), that builds a testbench from
  the configuration and its own arguments, values that step 5's fixture file
  gives as expressions (the inverter's load, the OTA's open loop's common mode),
  and reads nothing else. Fixtures may share a private helper of the same kind
  (the OTA's `_biased`, the inverter's `_testbench`); a fixture at another
  configuration is the fixture of a bench made at it, as the OTA's drift makes
  the follower at the nominal condition. Only fixtures build testbenches;
  preparations and the spec's hooks (`@operating_point`, `@activity`) call them.
- *A preparation*, `_prepare_<name>(self, *parameters)`, returns its
  simulations, each a fixture's testbench, its condition and the analyses that
  it states from the measurement's parameters and the condition. It takes every
  parameter of its measurement and ignores those that only its reader reads,
  reads no result, and computes nothing for its reader.
- *A reader*, `def name(self: object, data: MeasurementData, *parameters)`, is a
  function of its parameters and its data. The framework still passes the bench,
  but ty refuses any attribute of an `object`, so a reader can't read the
  bench's configuration or call its methods. What it needs beside its results is
  a parameter of its measurement: a value that the spec chooses, as a span, a
  step or a load, which the spec's call passes; or one that the bench's
  configuration fixes, which the bench binds (below): the CDAC's bottom plates,
  its DUT's pins, the voltage that the divider divides, the common mode about
  which the OTA's curve sweeps, the supply scale by which its drift scales the
  nominal offset. Where a fixture takes the value too, the preparation gives it
  the measurement's parameter, so that one value serves the testbench, the
  analyses and the reading, as the OTA's `_transfer_curve` gives its common mode
  to the open loop. What the simulation holds, a sweep's or a transient's x
  values, a source's current, the reader reads of its data. A reading that
  several readers share is a function of their data and their parameters (the
  double tail's `_read_cycles`, which its `cycles` and `offset` read before its
  port), never a method, and no reader calls another measurement's.
- *A call builder:* a measurement whose reader takes a parameter that the
  configuration fixes is private, `_<name>`, and the bench's method
  `<name>(self, *the spec's own parameters) -> MeasurementCall[...]` returns its
  call with each such parameter bound from the configuration, as
  `DoubleTailBench.cycles(differences, common_mode)` returned
  `DoubleTailBench._cycles.call(differences, common_mode, period=self.period, supply=self.condition.vdd)`
  before its port, and as the OTA's and the voltage divider's Python benches'
  `transfer_curve(span, step)` and `measure()` bound
  `common_mode=self.common_mode` and `supply=self.condition.vdd` before their
  ports. A spec declared it in a factory, `use(bench, bench.measure())`, and
  never stated a bound value nor named the private measurement. A builder reads
  the configuration as fixtures and preparations do, and nothing else. A
  measurement whose parameters are all the spec's own stayed public, and the
  spec called it as before, `(_bench, Bench.transfer_curve.call())`, as the
  inverter's Python spec did before its port (the user's decision of 2026-11-19,
  on review).
- *A search of several stages:* its preparation gives the first `Step`, as a
  preparation gives simulations; `advance(self, data, *parameters)` reads its
  results as a reader does, through functions of its data, its state and its
  parameters, and plans the next `Step` as a preparation does, from fixtures;
  its state message holds what the search has found and what it tries next,
  never the bench's configuration, the condition or the measurement's
  parameters, which each stage reads where a preparation or a reader reads them,
  a builder binding those that the configuration fixes; and its reader reads the
  final state, the last stage's sessions and its parameters. `advance` takes the
  bench, which its planning needs, so its `self` can't be `object`, and only
  this rule keeps its reading to those functions, as the double tail's and the
  StrongARM's searches do: a narrow planning `Protocol` for its `self` could
  hold it, if the pinned ty checks one.

So a bench ports mechanically: a fixture becomes a drawing whose values are its
arguments' and its configuration's expressions, a preparation a type's plan, a
reader its extraction, and a call builder the bench's instance of the type,
which binds `supply = condition.vdd` in data, evaluated at each condition, and
which a spec names (the proposal's decisions 3 and 7), as a spec names the
builder; a reader that read its bench would have nothing to read in its type.
Step 2 made a result's methods' arguments parameters that `prepare` takes and
ignores. A parameter that only the reader reads doesn't reach a request, so
adding one reruns a check's planning and reports, not its simulations: the
OTA's, the low-offset OTA's, the voltage divider's and the inverter's requests
and reports were the same bytes after it. bench.py was unchanged, until step 8
of proposals/done/measurement_api.md deleted it: `measurement`'s overloads tie a
reader's parameters and return type to its declaration whatever its `self` is.
`self: object` is a typing technique for the interim, not an isolation boundary:
a cast or reflection (`getattr`) gets past it, so that, as the purity test's
checks do, it catches mistakes until step 5's types receive nothing else.
*Rejected:* the spec passing a value that the configuration fixes,
`supply=condition.vdd`, to a measurement whose preparation ignores it (the value
is stated twice, and nothing holds the copy to the fixture: a divider configured
at 1.62 V and declared with `supply=1.8` read a ratio of 0.45 for 0.5 and 22.2
kOhm for 20 kOhm, through every check); a check in each preparation that such a
parameter equals its configuration, beside the spec's copy or the builder (a
test for each parameter in every measurement, which step 5 has no place for, as
an instance binds each value once; the builder prevents the mistake rather than
isolating the bench, since a call built by one bench and declared on another,
`use(low_supply_bench, nominal_bench.measure())`, or a declaration of the
private measurement past its builder, still disagrees, and a spec declares each
call on the bench that built it); the builder under another name, its
measurement public (a spec could declare the measurement with a value of its
own, as plainly as through the builder); a builder for every measurement (a
method that restates a call whose parameters are all the spec's); readers as
`@staticmethod`s that the framework calls without the bench (the pinned ty
accepts a staticmethod that returns another type than `result` declares, or
takes other parameters than `prepare`, which it refuses of a method: a
limitation of that ty, not of static methods, so that a ty that checks them may
make them the better form); readers as functions outside the class, passed by
`read=` (each measurement in two places, and `measurement`'s overloads doubled);
the rule by convention alone (nothing would refuse a reader that reads its bench
before its port); the value read back from the simulation, as the supply's node
voltage (ngspice's solution, not the source's value, so a figure could move in
its last digits); the condition or the prepared testbench given to the reader in
its data (its bench's state by another door, which step 5's types don't
receive); the value in a state that a one-stage preparation gives with its
simulations (a message for a number, a second channel beside the parameters);
fixtures as module-level functions of every value that they take (explicit, but
each spec's hook would restate the values that its bench factory gives the
bench, or the bench would forward each by a method, a second name for one
testbench).

## Measurement types

**`MeasurementType` is an interface: a type gives its parameters and result
messages, `plan` and `extract`, and a search `max_stages` and `advance`, and
inherits nothing.** A type is a class of its own whose members are
`MeasurementType`'s, a `typing.Protocol` with no method of its own
(ledare/spec/measurements/measurement_type.py), or a search's, `Search`, beside
it (the user's decision of 2026-11-18, proposals/done/measurements.md,
"Measurement types: the library"); what types share, as the crossing of a gain
with 1, is a function that they call, library/gain.py's `unity_gain`, which
OpenLoopResponse and LoopGain call. `plan(parameters, fixture)` gives the
simulations of the instance's one fixture, each its analyses, its probes, the
sources that it drives otherwise than the fixture (below) and, of one that
breaks a loop, the terminal at which it breaks it (`Simulation.broken` of the
plan message;
[netlists and simulation](netlists_and_simulation.md#the-simulator), "A break
moves a device's terminal onto a node of its own, ..."), of a search its first
`Step`; `advance(parameters, fixture, results)` a search's next `Step` or
`Done`; and `extract(parameters, fixture, results)` its result, leaving unset a
figure that it can't find. None of the three takes a `Condition`: none of the 26
types read `condition`, and every value that varies by condition enters through
the fixture's sources or the instance's parameters
(proposals/done/measurement_api.md, step 3). A type plans what it reads and
nothing else: the OTA's `loop` ran an operating point before its AC analysis
that no reader read, which its type doesn't plan, and whose figures from its own
request were the Python bench's to the bit on both PDKs
(proposals/done/measurements.md, step 5). A figure at another condition or of
another fixture is another instance, which the bench's expression combines, as
the OTA's drift is its offset at the condition less the supply's scale times its
offset at the nominal one, so that every simulation of an instance is of the
fixture and at the condition that the bench declares for it. Nothing that a type
does to what it is given reaches a request: each call is given a fresh `Fixture`
view from `Requests.views`, and the type's program writes each simulation as a
plan message (`Planned.plans`) without compiling any deck, taking each field
once (protocol.py, `taken` and `simulation_proto`): each analysis one of the
API's own dataclasses in `measurement_type.py` (`Op`, `Dc`, `Ac`, `Tran` or
`Noise`, where `Op` has no `sources` parameter: a type drives sources through
`drives`, and an analysis of another class, as one named `Op` of another module,
is refused), made again of its fields as plain floats, ints or strings, its
probes plain strings and its drives' values; the runner then writes those plans
into each stage's file of simulations, of its separate `CompileInputs` (holding
the full fixtures, the per-call conditions and the block's choices of the
simulator's estimates, which no type sees), which the PDK's compile program
compiles, in a pool's stage and in process alike, so that a view kept from one
call to another, a change undone before the plan returns, or a field whose value
changes as it is read, as a float subclass's, moves no request, and an array or
a subclass of str in a field is refused
(ledare/spec/measurements/program_test.py). `extract` reads no condition, as a
bench's reader reads none ("A bench holds its fixtures, ..."): what it needs
beside its results is a parameter, or a role's value in its fixture. *Rejected:*
a base class with shared helpers (behaviour by inheritance, which the user's
decision rules out); an `interface` attribute of roles, as the proposal first
sketched it, `Interface(nets=...)` (the roles are fields of the parameters,
below); a check that a call left its fixture as it was (it can't see a view that
a type keeps and changes in a later call, nor a change undone before it checks);
analyses of any class, their commands called once (a command is a call into the
type, and the API's five are all that the benches plan); a copy of an analysis's
fields as they are (a field may hold an object of the type's, which a later
reading changes); a plan of simulations at other conditions or of other fixtures
(an instance that measures more than the bench declares of it, as the OTA's
Python bench's `_systematic_drift` made the follower at the nominal condition
itself); `condition` passed to `plan`, `advance` or `extract` (none of the types
read it, and it coupled every type's program to `//ledare/spec:conditions`, PDKs
and the simulator).

**A measurement type measures one thing of one kind of fixture; a configuration
of the fixture that changes what is computed is another type, not a flag.** A
type's name says what it measures, and its docstring and its parameters' comment
say which fixture it expects, so that a bench's instance reads as what it
measures and a type's code makes one computation. The OTA's `loop` was an
OpenLoopResponse with `closed = True`: of its follower in unity feedback, whose
`inn` is its output, it read the closed loop's response T and reported T / (1 -
T), the loop gain, so that `open_loop_response(in_use, closed = True)` read as a
contradiction, and a bool hid what was measured. It is a LoopGain,
`loop_gain(in_use, ...)`, and an OpenLoopResponse reads a fixture whose loop is
open at the analysed frequencies, as `dc_gain`'s follower is (the user's
decision of 2026-11-19). Types that differ in their fixture alone share the rest
through a function that they call, and a result message where they report the
same figures: both plan one AC analysis and report `GainFigures`
(ledare/spec/measurements/library/gain.proto) of their gain through
library/gain.py, and each one's `extract` states in its line how it makes the
gain of the response. So too a fixture driven and read differentially, as a
fully differential amplifier's, is DifferentialLowPassResponse's, its roles a
pair of outputs and a pair of sources, every one bound, its response the
outputs' difference per volt of the sources', beside LowPassResponse, of one
source and one output, whose result, `LowPassResponseResult`, and figures,
gain.py's `low_pass`, it shares, rather than a second output and a second source
on LowPassResponse that a single-ended instance would leave unbound
(proposals/done/measurements.md, step 6). So too BrokenLoopGain is a type beside
LoopGain, whose fixture is any that holds a loop through a terminal inside the
block under test, and whose gain is the framework's at a break there, of which
it reports `GainFigures` through gain.py (proposals/done/loops_inside_blocks.md,
"The type"; "BrokenLoopGain is the loop gain at a terminal inside the block
under test, ...", below), rather than a `broken_at` field on LoopGain, which
would make one type compute T / (1 - T) of a response or T at a break by whether
a field is set. *Rejected:* the flag renamed,
`open_loop_response(in_use, unity_feedback = True, ...)` (still one type that
computes two things by a bool, under a name that says "open loop" of a closed
one); a neutral type with an enum,
`amplifier_response(..., feedback = "none" | "unity")` (a name that says nothing
of what is measured, and a switch in the type that each kind of feedback grows);
a result message of each type's own (the same three figures of a gain, which one
function fills, as two messages that nothing holds alike).

**Every measurement type — library and block-specific alike — gives each figure
in one unit, the exact unit string stated by its result field's
`(ledare.dimension)`, and a ratio in its linear unit, never its level: a spec
that holds the figure in another unit of its dimension states its limit in that
unit, into which an expectation converts the value and records it there.**
Originally established for library types and now enforced on every measurement
type's stated-dimension fields both by `program.py`'s `_checked`
(`quantity.check_result`) and at the runner's extraction boundary
(`ledare/spec/runner/figures.rs`), this lets the spec checker type every
measured quantity figure in its exact unit before any simulation runs. So
LowPassResponse gives its gain as the response's magnitude in V/V, as the
preamplifiers' Python benches computed it, where the RC low-pass's computed it
in dB, 20 log10 of it; the RC low-pass's spec holds it within 0.05 dB of 0 dB,
`within(amplitude_db(response.gain), q("0 dB"), factor = q("0.05 dB"), ...)`,
whose report records it in dB, as the OTA's spec holds its DC gain in V/V to its
requirement in dB, `amplitude_db(dc_gain.dc_gain)`. The conversion is the
quantity crate's, 20 times the platform's log10 of the magnitude, as numpy's
was, and `amplitude_db` scales a ratio as the crate converts its unit to dB
("Arithmetic on quantities follows its operands' kinds, ..."), so that each of
the RC low-pass's records stayed the Python's to the bit
(proposals/done/measurements.md, step 6). *Rejected:* the gain in dB from the
type (a level isn't a linear value, which arithmetic and statistics take
otherwise, "Arithmetic on quantities follows its operands' kinds, ...", and the
preamplifiers' figures would be the converted ones); the unit as a parameter (a
flag that changes what a figure is, as the entry above rejects); a type for each
unit (one computation twice).

**EnergyPerCycle is the energy that a window of a fixture's transient takes from
a supply: the charge that a voltage source, its role `source`, drives into the
circuit from `start` to `end`, by the trapezoidal rule, times the supply's
voltage, `supply`, which the instance gives; it plans the transient that its
parameters state, `step`, `stop` and `max_step`, and its fixture's sources drive
the cycle.** Its users are the power switch, whose gate's source draws the
gate's charge while sleep rises and stays high, at the supply's voltage, and
takes it back to ground after, at no cost to its supply, so that its window is
from the rise to the fall; and the inverter and the buffer, whose supply's
charge over their cycle's whole transient, 0 to 8 ns, is their energy, their
source `VDD` at the condition's supply. Each is its Python bench's
`supply * analysis.integral(t, -i(source), start, end)`, so that the switch's
figures are its Python's. The supply is a parameter, not read of the source: a
supply's DC value is its voltage, but a driver's source holds the gate's
waveform, whose DC value is 0, while the charge that it stands for comes from
the driver's supply. The energy is the charge times that voltage, which a driver
takes from its supply, not the ideal source's own ∫ v i dt, which leaves out
what a driver's transistor dissipates as it charges the gate. The transient's
options are the type's parameters, as it plans the simulation that it reads, and
the window lies within the transient, which the plan refuses otherwise, as
`analysis.integral` would read the transient's last value past its end. The
inverter's and the buffer's ports add no field: their cycle is a fixture whose
input a pulse drives ("A source's waveform in a transient that its bench fixes
is its fixture's, ..."), and their delays a PropagationDelay on that fixture, of
the same transient, whose request is the energy's. The comparators' cycles and
the buck stage's period carry energies of their own, their types' figures.
*Rejected:* ∫ v i dt (above); the supply's voltage read of the source (above);
the window as the whole transient (the switch's source takes back what it drove
as sleep falls, a net of nothing); the type driving its source with the pulse
("A source's waveform in a transient that its bench fixes is its fixture's,
..."); the charge as the result beside the energy (no spec reads it).

**SwitchedCapacitorStep is a switched-capacitor stage's step up and down: the
type drives the plate of the stage's sampling capacitor, its role `source`, at
`swing`, down to 0 V half a settling time in and up again a phase of two
settling times later, each edge a hundredth of one, plans the transient over
both phases in steps of a thousandth, and reads at `output` each step's settling
within `tolerance` of where it ends, its slew rate and the levels; its fixture
is the stage, whose capacitors and DC levels its bench states.** Its users are
the folded cascode and the Miller OTA, whose Python benches built the same step
(`step_testbench`) and read it alike, the Miller OTA its slew rates besides, the
fastest slope over a tenth of the step between 10 and 90 % of the way: one type
gives every figure, and leaves unset a slew rate whose levels the output doesn't
cross. The step is the type's, through a drive of the plate, not a waveform of
the fixture's ("A source's waveform in a transient that its bench fixes is its
fixture's, ..."): its size and its times are the type's parameters', and its
reading reads at those times, so that the drive and the reading can't disagree;
the drive is the Python bench's source to the byte, as parts.py's `vsource`
makes one of piecewise linear points. The swing is a parameter, the output's
step times the feedback capacitor over the sampling one, which the bench
computes of the use's range and capacitors as the Python spec did, so that the
type reads no capacitor of its fixture's; the phases', the edges' and the time
steps' fractions are the type's constants, both benches' alike. *Rejected:* the
step a piecewise linear source of the fixture's (its times stated in the fixture
and again in the type's window, which nothing holds alike); the capacitors as
parameters, of which the type computes the swing (the fixture states them too),
or as roles of a new kind (a role for a figure that a parameter gives); the slew
rates as a type of their own (one simulation of one step, which both users
read); the fractions as parameters (both users' alike, which a later user that
steps otherwise adds).

**LogicTransfer is a logic gate's transfer curve: the type sweeps the source at
its input, its role `source`, from ground to `supply` in `points` steps, and
reads at `output` the levels at the sweep's ends, the threshold where the output
first crosses, in its direction, `level` or, without one, the input itself,
unset where it doesn't cross, and the steepest slope in its direction;
`inverting` says which way the output goes.** Its users are the inverter and the
buffer, whose Python benches swept 200 and 400 points and read alike: the
inverter's threshold where its output equals its input, the buffer's where its
output crosses half the supply, and its gain the steepest slope by numpy's
`gradient`, the inverter's of its magnitude, its slope negative, and the
buffer's of its value, its slope positive, both the steepest in the output's
direction, so that one type gives both blocks' figures. The sweep's value is the
input's voltage, so the input needs no role: the proposal's table named one,
which the type would read only to find it the sweep's. The supply and the level
are parameters, as EnergyPerCycle's supply is, which a bench gives as
`condition().vdd` and `condition().vdd / 2`, so that the extraction reads no
condition. A threshold that the output doesn't cross is unset, as a type leaves
a figure that it can't find ("`MeasurementType` is an interface: ..."), so that
a spec that reads only the levels gets them. *Rejected:* a type for each
threshold (one sweep, read alike but for what the output crosses); the call's
error where the output doesn't cross (it would discard the levels and the gain);
a word for the threshold's kind (the format sets no enumeration, and the level's
presence says it plainly); the input's net as a role (above); the levels as the
output's extremes (a gate whose output goes the wrong way would read as one that
goes the right way).

**PropagationDelay is a logic gate's delays: from each edge of its input, its
role `input`, to the edge of `output` that it drives, each timed where it first
crosses `level`, half the supply, so that `inverting` pairs the output's rise
with the input's fall; it plans the transient that its parameters state, `step`,
`stop` and `max_step`, as EnergyPerCycle does, so that the two on one fixture's
cycle plan one request.** Its users are the inverter, whose spec holds the mean
of its two delays, `(cycle.rising + cycle.falling) / 2`, which its Python bench
gave as its one delay, and the buffer, whose spec holds each. Its fixture drives
the edges, as a pulse does ("A source's waveform in a transient that its bench
fixes is its fixture's, ..."), and a delay whose edge doesn't cross the level is
the call's error, as its Python benches raised. *Rejected:* the mean as the
result (the buffer holds each delay); the edges the type's drive (the cycle is
the fixture's, which EnergyPerCycle reads too); a delay left unset where an edge
doesn't cross (a gate or a fixture that fails, whose error names it).

**CurrentSettling is no library type: a current-steering DAC's update and a
mirror bank's output step are two custom types, the current DAC's CodeTransition
and the mirror bank's OutputStep, each its block's.** The proposal flagged
CurrentSettling as weak, its two users differing in fixtures, references and
arithmetic, and the current DAC's port decided each difference: the stimulus
(the DAC's six complementary controls stepping from code to code, the mirror
bank's one output's voltage ramping), the reference (a second simulation, the
final code's operating point, against each output's own current before the
step), the scale (LSB of twice the reference current, against a fraction of each
output's current), what is read (one differential of two ammeters, against each
other output by name), and what the DAC alone reads (its drivers' energy and its
residual charge). None is unified without moving figures, and each made a
parameter would give a type of two drives, two references and two scales whose
every parameter's meaning depends on another's, a union of two types, which "A
measurement type measures one thing of one kind of fixture; ..." rejects at the
`loop_gain` split (the user's decision of 2026-11-19). Their shared arithmetic,
a value at a time, a settling time and an integral, is
`ledare.spec.measurements.analysis`'s already. CodeTransition drives the
controls from each code's levels to the next's, its ramp, observation, skew,
longest step and integration its parameters, and reads the final code's
operating point of the same fixture, its error and residual charge at its
`samples`, its settling into its `band` and its drivers' energy, as the DAC's
Python bench's `transition` did; its fixture is CodeTransfer's, whose code
transfer, a testbench a code, is custom too (proposals/done/measurements.md,
"Custom types"). *Rejected:* CurrentSettling of a drive by code or by a source's
ramp, a reference of a final point or of the initial currents, a scale of LSB or
of a fraction (a union type); one of the two as the library's, the other its
variant (each user is one block's).

**The comparators' types read one kind of fixture, a clocked comparator whose
inputs a pair of sources drives, directly or through a DAC's capacitors, its
clock a pulse that rises half a period into each period: ComparatorCycles,
ComparatorOffset and RegenerationOffset, in the library, the StrongARM's and the
double tail's, and DecisionThreshold, the StrongARM's own; each reads the
inputs' difference at the clock's rising edge, gives both outputs' reset levels,
and adds up a cycle's charge from its supply and its clocks.** The two benches
stepped their inputs alike, a quarter of a period into each period over an edge,
and read each decision, its time and its window alike; where they differed, the
types unify each difference, moving only the StrongARM's figures, by rounding
(the user's decision of 2026-11-20; proposals/done/measurements.md, "The library
types"):

- *The reset level:* the StrongARM read the lower of its outputs at the reset's
  end, as its reset pulls them to the supply, the double tail the higher, as its
  pulls them to ground. ComparatorCycles gives both, `reset_high` and
  `reset_low`, and each spec reads its own: no flag, and no figure moves.
- *The energy:* the StrongARM integrated its supply's current and its clocks'
  each apart and added them, the double tail added the currents and integrated
  them once, which the type did at its port, moving the StrongARM's energies by
  the two sums' rounding, 2.1e-16 of them at most at the nominal condition. The
  type has since counted each clock's charge a time step at a time ("The charge
  that a source drives into a circuit is counted by the time step, ...", below).
- *The input:* the double tail's inputs are a DAC's top plates, which a step of
  its sources reaches only in part, so it read the inputs' difference at the
  clock's edge; the StrongARM's sources drive its inputs, and it read their
  difference. The types read the inputs at the edge, the one reading right for
  both, in its offset's scan and in its regeneration's line; for the StrongARM
  it differs from the sources' difference by its sides' rounding, 3.3e-16 V at
  the common mode of 1.65 V on gf180mcuD, so that its offsets move by a few
  times 1e-16 V. Its regeneration reads them so too since its port, which
  changed its Python first: each stage centres on what the stage before found,
  and after layout a centring's sources stood an ulp or two from the bench's on
  both PDKs, a request that the switch would have simulated again, so that its
  regeneration offsets and their gradients' figures are the type's to the bit.
  DecisionThreshold, which brackets the StrongARM's threshold in its sources'
  difference, keeps it.
- *The figures of a DAC:* the double tail read the kickback, the residual where
  an input repeats, and its first stage's precharge level. ComparatorCycles
  reads the first two of any comparator, of its inputs at the edge, up to the
  latch's commit, `commit_fraction` of the supply, and the precharge level of
  the nets that its role `precharged` binds, the double tail's fn and fp, which
  it saves as probes; of none, none. Its offsets' simulations saved fn and fp
  too, which no reading read: a type plans only what it reads, so the double
  tail's port changed its Python first, dropping them, which moved no figure,
  every report of its checks the same bytes. Its spec held every residual's
  magnitude, of the cycles that have one, a dict of them by their positions;
  ComparatorCycles gives them as a figure of its own, `residuals`, a map from
  the position of each cycle whose input the next repeats, in decimal digits, to
  its residual, which a spec reads across, `worst(abs(cycles.residuals))`, as a
  Python helper becomes a type's figure rather than a format word, as `decided`
  did (the user's decision of 2026-11-20). The runner reads a map across its
  keys sorted by their code points ("A spec reads a result's map in an order
  that it states, ..."), which is the positions' order while every position is
  one digit: the double tail's bench repeats the inputs of its cycles 1 and 3 of
  five, so its records are the Python's keys and order. Past position 9 the
  orders part, `"10"` before `"2"`, where the Python's dict kept the positions'
  order: `each(...)` would record the keys in code-point order, and
  `worst(...)`, of residuals that tie for nearest failing, the first in that
  order (`limits::measure`), `"10"` where the Python recorded `"2"`. Rejected: a
  map keyed by `int32`, which would keep the positions' order past 9 (the runner
  and the checker read across maps keyed by strings alone, and no bench repeats
  a tenth cycle's input); `worst` passing over the elements whose figure is
  unset (a type leaves unset a figure that it can't find, so that a failure
  would pass in every spec); `worst` of a dict written in the spec (which would
  restate which cycles repeat, as the bench's differences say).
- *The regeneration's warm-up cycle,* the one from the initial operating point
  before each stage's three: the StrongARM's at the stage's highest input, which
  decides well away from its threshold, the double tail's at its middle, where
  its DAC's top plates must start, so that its inputs at the edges stand about
  the middle. Either cycle at the other's would be wrong for its comparator, so
  its input is the type's parameter, `warm_up`, the middle plus that many of the
  stage's steps, a stimulus that the parameters choose, as `span` is, not a
  configuration of the fixture. Each stage centres against the middle cycle's
  input at the edge.

Every simulation that a type plans is its bench's request to the byte, on both
PDKs, the double tail's offsets' since its port dropped those probes, so that
neither port reruns a solver action for it, and its figures from the bench's own
simulations are the bench's readers', the double tail's to the bit and the
StrongARM's within those moves (each port's tests of its types held them until
its switch, at which no solver action reran); each port listed the StrongARM's
moved figures in its comparison, each with its tolerance and why
(proposals/done/measurements.md, step 6). A type reads its fixture's clock from
its role `clock`, its pulse's period, edges and width, which give the Python's
windows' doubles at the clocks' 5 and 3 ns, the inputs' common mode from their
sources' DC values, as InputRecovery does, and the supply's voltage from its
source's (ledare/spec/measurements/library/comparator.py, which the types
share). It refuses a clock whose times would put a reading where its cycles
aren't, before it plans: times that aren't finite and more than 0, a clock that
doesn't fall at its period's end, within its times' sum's rounding, so that a
cycle's outputs would be read in the next cycle or past the transient, and edges
longer than a quarter of its period, in which the inputs, which change a quarter
of a period in, wouldn't settle while it is low; and a reading past the
transient's end, of results that don't cover it, where `analysis.value_at` would
give the last sample's value for another time. Its transient takes a 400th of a
period a step by the trapezoidal rule, as the benches' did; ComparatorCycles'
and DecisionThreshold's parameters may refine the step and integrate by Gear's
method (`max_step`, `gear`), which a spec leaves unset, for a test or a script
that measures beyond its spec, as CodeTransition's do: the StrongARM's history
test and its characterization. *Rejected:* two families of custom types, the
StrongARM's three and the double tail's, near duplicates of each other with a
shared helper (six types where three read one kind of fixture, and a third
comparator would find no library type); a flag of the reset level's side, or of
the input as set or read (a configuration that changes what the type computes,
which makes another type, "A measurement type measures one thing of one kind of
fixture; ..."); one warm-up for both (wrong for one comparator, above); the
clock's period and edges as parameters (stated twice, the fixture's pulse's and
the instance's, with nothing to hold them alike).

**The charge that a source drives into a circuit is counted by the time step: a
step's charge where it is more than 0, never the samples of its current that
are.** A source that stands for a driver returns charge to ground that its
supply gets no credit for, so the energy that a comparator's clocks and the
current DAC's controls take (ComparatorCycles, CodeTransition) counts what they
drive in and leaves out what they take back. Which is which is read of each time
step's charge, by the trapezoidal rule (`analysis.driven_charges`). The running
energy that `show` draws adds up the same charges, so that it ends at the
figure. After an ideal edge, a transient that the trapezoidal rule integrates
may ring: a current alternates about its value from step to step. That cancels
within each step's charge, where the samples more than 0 alone would add half of
the ringing's amplitude, as the types' readings did at first. Before layout,
nothing damps the StrongARM's clock edges, and `clkb`'s source's current
alternates by about ±95 µA through the evaluation: its worst energy per decision
on sky130A read 490.9 fJ by the samples, 2.6 % within its 503.75 fJ limit and at
a condition that isn't the worst, and reads 381.3 fJ by the time step, as Gear
and a tenth of the step give it (the StrongARM's README, "Dummy switches",
compares them). The two readings are one in the limit of short steps, and of a
smooth current they differ only in the steps in which it changes sign: the
current DAC's energies, integrated by Gear, moved by 0.42 % at most.
EnergyPerCycle and the supply of ComparatorCycles count their source's net
charge, in which the ringing cancels as it is. The function is `analysis`'s,
beside `integral`, as a block's own type calls it too. *Rejected:* a spec that
recomputes its worst condition by Gear and reports both figures (a second
simulation, for a difference that the reading needn't have, at a condition that
the ringing chose); Gear for the comparators' transients (it moves every figure
of their waveforms, and is no nearer the refined energy); a resistance in the
clocks' sources (200 Ω or more hides the ringing, but the comparators' clocks
keep their ideal edges, as no use states what drives them: "A logic block's
activity drives its input from gates, ..."); shorter steps for the samples'
reading (at 1600 a period, four times the spec's, it is still about 2.5 % high);
the clocks' net charge over the cycle (it credits a driver with what it returns
to ground).

**OutputNoise integrates each noise spectrum as a piecewise power law over its
band `[start, stop]` and reads each `spot` density from the same segments.** Its
parameters (`ledare/spec/measurements/library/output_noise.proto`) bind `output`
(`ledare.Net`) and `source` (`ledare.Source`, requiring a nonzero finite AC
magnitude), state the band (`start`, `stop` in `Hz`, and `per_decade`) and any
`spot` frequencies within it, refusing a spot outside `[start, stop]`; its
result reports `output_noise` and `input_noise` in `V`, and `output_density` and
`input_density` in `V/Hz^(1/2)` (which `ledare/quantity` reads already).
Integrating `P(f) = s(f)^2` on each positive segment as
`s(f) = s0 * (f / f0)^alpha` via `expm1(x) / x` (with the non-positive-exponent
form so the factor stays in `(0, 1]`, and segment RMS values combined with
`math.hypot` to avoid squaring overflow or underflow) is exact for both white
noise (`alpha = 0`) and `1/f` flicker noise (`alpha = -1/2`, where `x = 0`)
without cancellation. When either endpoint of a segment is zero, both spot
lookup and integration treat the original segment as linear in density `s(f)`
and integrate `s(f)^2` on any subinterval `[a, b]` of it as
`(b - a) / 3 * (sa^2 + sa * sb + sb^2)`. When `stop / start` is not an exact
whole number of decade steps, `plan` extends ngspice's stop frequency to the
first grid step at or above `stop` so the simulated grid always brackets `stop`,
and `extract` integrates and evaluates spots strictly on `[start, stop]`.
*Rejected:* reading ngspice's integrated-noise plot (requires two outputs per
analysis and covers only ngspice's whole simulated grid); linear trapezoidal
integration on density or power (both `1/f` power and `1/sqrt(f)` density are
convex in linear frequency, so trapezoidal integration overestimates them at
coarse decade spacing); a flag on `OpenLoopResponse` or `Ac` (a type measures
one thing of one kind of fixture).

**BrokenLoopGain is the loop gain at a terminal inside the block under test, the
loop broken there: the framework's T by Tian's method, of which the type reads
LoopGain's figures, `GainFigures`, its phase margin only where the sweep
establishes the phase that it is read from, T real and positive within 5 degrees
at the sweep's lowest frequency, and where |T| falls through 1 once.** Its
fixture is any that holds the block at an operating point where a loop passes
through the terminal that `broken_at`, a `ledare.Terminal`, names, `DUT/M11.g`,
as fd_ota's common-mode loop passes through no net of its fixture, which
LoopGain can't read (proposals/done/loops_inside_blocks.md, the user's decisions
1, 5, 6 and 8 of 2026-12-10). The type plans one AC analysis that breaks the
loop there (`Simulation.broken`) and reads T of its result (`Result.broken`).
The framework moves the terminal onto a node of its own, runs the analysis with
a series voltage and then a shunt current injected there, every other source's
AC value 0, and combines the two runs into T = S / (1 - S), S = v_V + i_I + 2
(i_V v_I - v_V i_I), which is (y12 + y21) / (y11 + y22) of the rest of the
circuit's admittances at the break
([netlists and simulation](netlists_and_simulation.md#the-simulator), "A break
moves a device's terminal onto a node of its own, ..."). In the paper's terms
(Tian, Visvanathan, Hantgan and Kundert, "Striving for small-signal stability",
IEEE Circuits and Devices Magazine 17(1), 2001), its Eq. 30 of A = -i_I, B =
-i_V, C = v_I and D = v_V: the true return ratio, the sum of the normal return
ratio y21 / (y11 + y22) and the reverse one y12 / (y11 + y22).

- **What T judges.** T is exact at its break for any impedances on either side,
  and counts transmission both ways, so that a drain breaks as a gate does. 1 +
  T is the closed loop's determinant over a reference that the broken circuit
  gives, so T judges the loops through its break with every other loop closed,
  and doesn't by itself show every pole of the circuit. Where a critical wire
  breaks every loop, its Nyquist reading judges the whole network; elsewhere a
  break's margin is the margin of the loops through it, as fd_ota's M11 gate
  reads 5 degrees below its M16 gate, by a second loop through `nbias`. So a
  break is a choice: a circuit of one loop reads the same at every break, and a
  circuit of several reads each break's own.
- **The phase reference is established, not assumed.** gain.py's `figures`
  unwraps the gain's phase from the sweep's lowest frequency, which is T's DC
  phase only where T there is real and positive. The type takes it so within
  `REFERENCE_TOLERANCE_DEGREES`, 5 degrees, where fd_ota's T at 1 Hz is 0.01
  degrees from real and a dominant pole lags it so far at 0.087 of its
  frequency. Otherwise it leaves `phase_margin` unset, which an expectation that
  reads it records as its error, and its figure's caption gives T's phase there
  and asks for a lower start. It names no cause, as one point can't tell a sweep
  that starts too high from a loop whose feedback is positive at DC, as M11's
  collapsed drain reads after layout. Its DC gain and its crossing are read
  either way.
- **The sweep's start is the bench's precondition.** It starts well below the
  loop's dominant pole, which the docs state (measurement_types.md, "Ledare's
  library"). The check sees T's principal phase at one frequency and can't tell
  0 degrees from -360 degrees: a loop of three poles and a right-half-plane
  zero, swept from above its poles, passed it in review and read +182.3 degrees
  where a sweep from below them reads -177.7 degrees.
- **One fall through 1.** Where |T| falls through 1 more than once within the
  sweep, as a loop with peaking at high frequency may, each fall has a margin of
  its own: a loop in review read +90 degrees at its first and -116 degrees at
  its second. The type leaves `phase_margin` unset there and its caption names
  each fall. `unity_gain_frequency` stays the first fall's, as LoopGain's is.
- **Its figure** is LoopGain's Bode figure (gain.py's `broken_loop_figure`, by
  `_bode`), its caption naming the break and why a figure is missing; it places
  the crossing where the margin is unset, which LoopGain's figures never are.
- **Its test is a loop of the library's own**
  (library/broken_loop_gain_test.py), not fd_ota's follower, whose figures a
  resize of fd_ota would move: a loop across the gate of an NMOS of gf180mcuD's
  that an ideal source drives, so that T at the gate and LoopGain's T_cl / (1 -
  T_cl) of the same fixture are one loop gain. On 2026-12-10 they agreed to
  8e-14 of the DC gain, 2e-15 of the crossing and 7e-14 degrees of the margin,
  57.0 dB, 95.4 MHz and 59.1 degrees. Its figures are held to those found apart
  from gain.py of the same simulation's T, and a sweep that starts above the
  pole and the loop with its feedback positive each leave the margin unset.
  Loops of known form, given to its program as the framework gives T, hold the
  rest: two falls through 1, a margin past -180 degrees that only an unwrapped
  phase reads, and a sweep from a tenth of a pole. A spec of the same loop,
  `//framework_tests/public_api:looped_follower`, runs it through the runner's
  planning, the simulation and the report. fd_ota's checks are its spec's (the
  proposal's step 4).

*Rejected:* LoopGain with `broken_at` ("A measurement type measures one thing of
one kind of fixture; ...", above); the names `LoopGainAt` with `terminal`, which
reads oddly beside an instance's `at = pvt(...)`, `InternalLoopGain`, which
names where the break is and not the loop, and ReturnRatio, Bode's return ratio
of a controlled source, the device-based quantity (the user's decision 6:
BrokenLoopGain, with `broken_at`, a phrase that designers use); the phase
reference assumed at the sweep's lowest frequency, as LoopGain's is (a margin
read of a sweep that starts above two poles is 360 degrees off, and one of
positive feedback at DC judges no stable loop); the cause named from T at the
start, positive feedback at DC where T is near negative and a late start
otherwise (one point tells neither: a one-pole loop swept from a tenth of its
pole was said to start above it); the first fall's margin where |T| falls
through 1 again (an expectation passes on it where a later fall fails); a
tolerance as a parameter (a loop's T below its dominant pole is real to far
better than 5 degrees, and a sweep that starts too high is the bench's to move);
the type running two simulations and combining them in Python (the user's
decision 8: it would coordinate two runs and pair their results, and the
arithmetic that has to be exact is tested once, in Rust, beside the break); the
normal return ratio alone, Middlebrook's null double injection (it ignores y12,
gives the break a direction and reads nothing at a drain); Middlebrook's single
voltage injection (inexact where the device's side draws current, as a gate's
capacitance does at crossover; the user's decision 1); the raw per-run vectors
in the result (no type needs them); the device-based return ratio of a MOSFET's
transconductance (it needs the model's internals, and differs from the
loop-based value where the device has several controlled sources, as a MOSFET
has); breaking a passive's terminal or a body (a passive's extracted card has no
place, and a body is a well that many devices share after layout).

**A measurement type shows the figure that it judges, as an optional `show`
given what `extract` was and the result that it gave (figure.proto,
measurement_type.py's `Shows`): its curves, its result's fields as markers and
as places on its axes, its reference lines, and one sentence of how the result
is read; a verification view's own actions call it, and the view draws a spec
line's limit on a figure only where the line's expectation judges a placed field
as it is, bare, by one constant member of a collection, or across a placed
collection with `each(...)` or `worst(...)`; a line that converts the field to
dB judges it but draws no limit on it.** A type knows how its value is read off
its simulations, which neither the view nor the spec does, so it states it,
sharing its computation with `extract` so that what it shows is what was judged;
the spec knows the limit, so the view adds it, of a bare field path
(`loop.unity_gain_frequency`), of one constant member of a placed collection
(`response.absolute_error[0]`, `response.outputs["outa"].low`,
`response.outputs["outa"].settling[1]`, whether standalone or an entry of
`each({...})`, taking the expression's constant key or non-negative index as the
judged member), or of `each(measure.path)` or `worst(measure.path)` over a
placed collection — a repeated quantity, a string-keyed map of quantities, or a
dotted path crossing at most one unindexed collection (repeated message or
string-keyed map of messages) with optional constant non-negative decimal
indices `[n]` on unnamed repeated fields after that collection (`outputs.low`,
`cycles.decision_time`, `outputs.settling[1]`, `outputs.absolute_error[0]`),
including a list slice (`worst(weights.dnl_magnitude[1:])`) matched to the
unsliced placed path — and of no expression of fields, as `abs(...)` or
`each(3 * sigma(...))`, nor of negative indices or unwrapped `each({...})`. A
line that converts the field to dB, `amplitude_db(open_loop.dc_gain)` or
`each(power_db(...))`, judges that field, whose figure it shows
(results_html.rs, `judged_field`), but draws no limit on it
(`converts_judged_field`) and carries no field's unit: its limit is in plain dB,
which doesn't say whether it is a ratio of amplitudes or of powers, as no type
carries it ("A spec check's results are shown by ...", whose margins in plain dB
have no percentage for the same reason), and a place on the field's axis, in its
linear unit or in the dB that its type plots it in at its unit's power degree,
needs that ratio. So the figure of every gain that a spec holds in dB, which
converts it, shows the gain without the limit, which the line's strip, value and
margin still show; the page marks the line converted (`bc`), so that the
figure's caption, of its own figure or a fallback, gives no axis as the reason
that the limit is missing, as it does of a field judged as it is that no axis of
the figure places. A line that judges a field as it is, on an axis in dB, has
its bound in the field's unit before it is placed (results_html.rs,
`field_limits`), as like units cancel since the proposal's step 5 and a limit of
`100 W/W` or `10000 %` on a gain in `V/V` is the gain's 100, at 40 dB, which the
limit's own spelling, read by `plotted`, would draw at 20 dB or not at all; the
units say where it stands, never a word. Every line that judges a field as it is
carries the field's unit (`Line.field_unit`), which the type's result declares.
A ratio's figure stands on an axis in dB, and a figure in dB on a ratio's axis,
by the quantity crate's `plotted`, which converts a value of a unit of no
dimension written as a ratio of like units to and from `dB`, and a density of
one, as `(W/W)/Hz`, to and from `dB` over the same denominator, `dB/Hz`, at the
power degree of what it is written as a ratio of, 20 log10 of `V/V` and 10 log10
of `W/W`, and which figures alone call, the view's and a measurement type's
(`quantity.plotted_in`, figure.py), as a type plots a gain that it computes in
dB itself; no expression's arithmetic, comparison or `to()` converts so, since
the decibels and ratios proposal's step 4 ("Arithmetic on quantities follows its
operands' kinds, ..."). *Rejected* for it: a converted line's limit placed by
the ratio that its conversion's word names, `amplitude_db` an amplitude's and
`power_db` a power's, read from the expectation's text (`field_figure`, as the
view placed it before this rule: the page would place some converted lines'
limits and not others by a rule that a reader can't predict, as the ratio of a
value in plain dB is no fact of its type); the ratio typed through the quantity
crate's arithmetic and recorded on each measurement, for the view to place the
limit by (a literal, mixed words, a table and arithmetic still leave values
whose ratio no rule says, and the crate, the run and the report would carry a
fact that no value, verdict or margin reads, for the page alone); the
conversion's figure on the field's axis as it is (`power_db` of a gain in `V/V`
would stand at half its dB); a type's figure of a gain in `V/V` on an axis in
`V/V` once dB stopped converting (every type that plots a gain plots it in dB,
and its figures would change); `plan` converting a ratio's unit to dB for
figures (every expression would then mix them as before). A `FieldPlace` names
the path once without the free collection's member key or slice (every member of
that collection shares the axis; an index `[n]` is allowed only on unnamed
repeated fields after the free collection, never before it or on a singular,
map, or named-list field); a `Marker` adds an optional `key` with explicit
presence (the map key, including an empty string, a repeated named message's
`name` field where its message carries a singular `string name`, or an unnamed
repeated field's index in the whole list as a decimal string, matching
`proto::Line.key` and `proto::Cell.every_key`), which the view draws only when
the line (`each(...)` or a constant-member line) or condition (`worst(...)`)
judging that member is open so that many members on one panel do not clutter it.
A `Curve` may likewise bind itself to a collection member with both `collection`
(the result path up to and including the free collection, implicit presence so
unkeyed curves add no wire bytes) and optional `key`, plus optional
`more_collections` where one curve serves several collections with the same key
(each collection and member verified by `figure.check` against the result,
refusing either without the other): when the open line or `worst(...)` cell
judges a path crossing any of the curve's collections for that member (matched
in Rust when writing the page's data, never by string surgery in the script),
the view draws that member's curve as chosen with hover readout priority
wherever it stands among the panel's curves, every other curve on that panel in
the quiet plain role (no new ink), and filters other conditions' faint curves
and the other stage's dashed curve to that member; where a keyed panel lacks a
curve for the judged member, all curves stay quiet with no readout and a note
under the figure says so, and a line of another collection leaves the panel as
unkeyed. A type keeps all of its data and never crops curves to make a crowded
panel readable; instead it may state an opening range per axis (`Figure.open_x`
when `shared_x`, else `Panel.open_x`, and `Panel.open_y`, in the axis's unit)
chosen from the data (`figure.open_around`). `figure.check` holds each opening
range finite, ordered, positive on a log axis, overlapping the panel's drawable
data (a point inside or a line-curve segment crossing the opening window on
drawn scales; point series have no segments), requiring all panels' x axes to
have the same unit and scale when `Figure.open_x` is used with `shared_x`, and
containing every marker of a field placed on that panel with no float tolerance
(limits may lie outside, and an opening range that covers everything determining
the panel's unpadded whole range on that axis is allowed and left unzoomed by
the view). When an opening range is narrower than the panel's unpadded whole
range on that axis — whether drawn data, own or sibling limits, reference lines,
markers, or an explicit domain extend beyond it — the view opens zoomed to that
range (never for a fallback figure shown for a budget-dropped condition, which
opens on its whole range with no chip), places a toggle chip in the panel's
title row ("Zoomed in · show all" / "Whole range · zoom to reading"), and draws
every edge that drawn data or the line's own limit continues past torn in the
accent colour with a note giving the extreme in that direction and naming any
off-panel own limit (on a shared x axis, the left and right tears appear on
every panel and the note once on the last; a note that does not fit inside the
frame without covering an earlier label drops the limit's name and then drops
the note while the tear stays and the chip's accessible name and `title` always
carry the full notes; a sibling's limit or reference line beyond an edge tears
nothing and gets no note). `figure.check` holds every field path (at most one
unindexed collection, with optional constant non-negative decimal indices on
unnamed repeated fields after it; non-empty when placed, every member set for an
unindexed path, or for an indexed path at least one member holding the indexed
element and every present element set — skipping members where the indexed
element is absent because its repeated field is shorter or an intermediate
message before the last index is unset — and convertible to the axis's unit) and
every field marker (singular or keyed, requiring its named member and every
field and indexed element along its path to exist and be set) to the result's
quantity on its placed axis or explicit `value` within float round-trip
tolerance (`rel_tol=1e-9, abs_tol=1e-15`), and refuses one on a panel that
places its field on no axis and gives no value. Sibling limits from multiple
lines of one `each(...)` expectation that share identical bounds on one field
and axis collapse into one sibling line. The call is the protocol's `Show`,
beside plan, advance and extract, made by the view's rule (`_view_figures`,
`ledare/view/spec/figure_requests.rs`) from the pool's last plan, first round,
simulated stages' plans (`RunnerPoolInfo.plans`), results (each analysis's
result naming its plot in the pool's results and each series its vector there,
holding no simulated value, as `extract` writes it) and extractions, of a type
whose description says that it shows, and answered by `LedareMeasurementShow`
through `simulation.bzl`'s `answered_calls`, taking the same results'
directories in the same order as declared inputs (so show answers are keyed on
the pool's results' directories, as extractions and advances are, and
stale-results removal precedes them through the pool's last plan), so that
building a check runs nothing more and no simulation reruns; a type without
`show` describes itself as before. A curve's `kind` (`CurveKind`: line by
default, `POINTS` for discrete samples) lets a figure draw discrete measurements
such as a DAC's codes or a capacitor array's weights without segments suggesting
values between them, while keeping line curves' serialized bytes unchanged when
unset; discrete point series are never thinned by the view (so a type uses
`POINTS` only for series few enough to read as points). A figure places every
quantity (singular or collection) of its type's result on an axis, or its type's
test lists it, with why, as a rate that is no position on a figure against time,
which a marker gives as its value instead (`Marker.value`), or an input-referred
noise of a figure of the output's; and where a line judges a field that its
figure doesn't place, or an expression of fields, the page says so in a sentence
under the figure, so that a sibling's limit is never the only limit on it
unexplained (the Miller OTA's unity-gain and phase-margin lines showed only
`dc_gain`'s). _Rejected:_ the figure in `extract`'s result (every report and
sign-off check would rerun at each change of a figure, and carry its curves);
the view reading the curves by each type's name (the type's knowledge in the
view, twice); a show call in the pool (a check would run it whether a view is
built or not); limits drawn on expressions of fields (a statistic's bound is no
point of the figure); a rate's limit drawn as a slope (a slope's angle reads as
no value); a separate `Points` message beside `Curve` (duplicates coordinates
and forces every consumer to encode, thin and merge two parallel lists);
per-member keys or indices before a collection on `FieldPlace` (unneeded when
all members share one axis and would make a single collection's placed path
ambiguous); drawing every collection member's marker at once (clutters a panel
with 8 or 13 overlapping labels); two free collections in `FieldPlace` such as
unindexed `outputs.settling` (two free collections cannot be keyed by one
`Marker.key` or `Curve.key` string, and different indices of a repeated list
such as 1% and 0.2% settling carry distinct limits); slices in `FieldPlace` (the
collection is one whole axis, and the runner keys sliced elements by their
whole-list indices); per-member ink colours for sibling curves (duplicates roles
and breaks the figure's palette); a type cropping its curves (hides data
silently, and markers and captions then depend on the crop); an inset map of the
whole curve (takes plot area in small panels); the view choosing the opening
range itself (it does not know what is judged).

**A type's roles are the fields of its parameters message whose types are
`ledare.Net`, a net of its fixture's testbench's own module, and
`ledare.Source`, an independent voltage source there, each by its name,
`ledare.Probe`, where a voltage is read inside the block under test, by its
path, a net's, `DUT/tail`, a device's terminal, `DUT/M1.g`, or an instance's
port, `DUT/X1.out`, and `ledare.Terminal`, a MOSFET's drain, gate or source
inside the block under test, by its path, `DUT/M11.g`
(ledare/spec/measurements/roles.proto); these full names stay as they are, and
so do their meanings but `ledare.Probe`'s, which widened from a net's to a
voltage read where it is named, and a new kind of role is a new message.** The
roles are the type's fixture interface, stated explicitly, never by a convention
on nets' names (the user's decision of 2026-11-18,
proposals/done/measurements.md, "The user's decisions", 2). The format's type
checker recognizes a role field by its message's full name, without importing
roles.proto, and checks that it names a net of the fixture, or an element of the
role's kind; a type's program checks the same before it calls the type, so that
a singular role unbound, or one that names what the fixture doesn't have of its
kind, is the call's error, and a repeated role may bind none. A type reads a
role through its fixture, `Fixture.net`, `Fixture.source`, `Fixture.probe` and
`Fixture.terminal`. The view holds none of the block's devices, so
`Fixture.terminal` checks the path's form alone, an instance's name, then a
device's and its terminal's, and gives the path, which the runner's planning has
found in the block's schematic before any type runs (below). `ledare.Source` is
a voltage source alone: the simulator saves the currents of voltage sources
alone, and a DC sweep sweeps one (`dc V<name>`). A probe, the first role of a
net inside the DUT, came at the resistor-load preamplifier's port, which reads
its bias nodes: its path's first part an instance of the testbench's, which the
checker holds to the block under test's element and the type's program to the
testbench, and the net inside the simulation saves, as an extracted block keeps
its schematic's names. `Fixture.probe` looks up the pre-resolved net in
`FixtureView.probes`, which the runner builds with
`spec_decode::lookup::fixture_view`: of a net's path, by the probe walk of
ledare/sim/compile/probed.rs, the path's parts joined by a slash, the last the
net, so that `DUT/X1/mid` is X1's net `mid`, and in an extracted block's SPICE
text, on the fixture's PDK, the net that the schematic's path names
(proposals/done/looks.md, step 1, where the path was dotted, `DUT.tail`), which
a type saves (`Simulation.probes`); and of a connection's path, `DUT/R1.b` or
`DUT/X1.out`, which the planner tells by the bench's `term(...)` or `port(...)`
and the framework's Python, which is given paths alone, by the fixture's circuit
(`sim_compile_reading::connection_at`), whose voltage its simulations read where
it is named, the view marking it a reading (`FixtureView.Probe.reading`), which
the runner walks by the reading's walk before any type runs (`reading_probe`,
lookup.rs, of the PDK's diodes' sides in planning, and of the framework's Python
`fixture_view`, decode.py, by `fixture_view_of`, of the PDK that it is given, as
`testing` and `measured` give it theirs, so that a unit test's view refuses a
diode's other side as the planning does) and the type's program carries among
its simulation's readings (`Simulation.readings`; netlists_and_simulation.md, "A
voltage at a device's terminal or an instance's port is a reading of weighted
nodes, ..."), so that `DUT/R1.b` is R1's terminal `b`, whatever net a schematic
names `R1.b` (proposals/done/names_and_terminals.md, step 5, "Only what an
author writes is read so"). A type gives its figure by its path inside its
instance, `tail` of `DUT/tail`, `R1.b` of `DUT/R1.b` and `X1/mid` of
`DUT/X1/mid` (`ProbedNet.name`), beside the nets' figures of its kind, as
OperatingPoint's voltages and InputRecovery's `least` and `greatest`, so that a
figure keeps the name that a bench gave it, the same before layout and after it,
two of one name refused; the checker keys it alike, of the path alone, after its
first slash. A terminal, the fourth role, came with a loop broken inside a block
(proposals/done/loops_inside_blocks.md, step 1): written as a device's terminal
is in a path, the instances that hold the device joined by a slash and the
terminal as a reference is written, `DUT/M11.g` and `DUT/X1/M3.g`, as
proposals/done/looks.md writes a terminal's current, `i(term("DUT/M1.d"))`; its
first part the block under test's element, which the checker holds as it holds a
probe's, and a device's name and a terminal's after it; `spec_runner plan` finds
it by the terminal walk (ledare/sim/compile/terminal.rs), its own, never the
probe walk, which reads `DUT/M1.d` as a net named `M1.d` where the compile
contract names a net so, through an extracted block's schematic, and refuses,
before any type runs, a device that the block lacks, one that isn't a MOSFET and
a terminal other than `d`, `g` or `s`
([netlists and simulation](netlists_and_simulation.md#the-simulator), "A break
moves a device's terminal onto a node of its own, ..."). A simulation breaks a
loop at it (`Simulation.broken`), and no figure is named after it. A role that
binds a current source or any element is a message of its own when a type first
needs it. *Rejected:* `ledare.VoltageSource` (circuit.proto's element of that
name is in package `ledare`); a role of any source (a current source's current
isn't saved, nor swept); the roles as fields of `ledare_measurement` (the user's
decision, 2: build metadata, untyped, apart from the schema that holds the rest
of an instance); a probe as a string parameter (a net named by convention, which
no checker holds to the fixture); a probe's figure by its path, `DUT/tail` (a
bench's labels, `tail_voltage`, would read the instance's name, and sort before
every net of the testbench's own); by its net's name inside the innermost
instance, `mid` of `DUT/X1/mid` (two instances' nets would share it); a path
written with dots, `DUT.X1.mid`, split at every dot (a net whose name holds one,
`R1.b`, read as an instance's net, which the simulation never saved) or walked a
net of the rest before an instance (a module's net `X1.mid` hid instance X1's
`mid`, and the checker, which has the block's ports and not its netlist,
couldn't tell a net's dot from an instance's); a terminal's voltage read through
a field of a terminal's role, `ledare.Probe` staying a net's
(proposals/done/names_and_terminals.md, Decided 13: `DUT/M1.d` would stay a net
in a probe and a terminal elsewhere, and a role would widen all the same, as
`ledare.Terminal`, a MOSFET's terminal alone, would have to take a passive's
terminal and an instance's port, or a third role would; every type that takes
probes reads a terminal and a port with no field more, the downstream
`latch_amp`'s `transient_readings` among them).

**A measurement type is a program of its own, which
`ledare_measurement(name, src, parameters, result)` builds, and one run of it
serves every instance of its type in an action: it reads a file of `Requests`
and writes `Responses` (ledare/spec/measurements/protocol.proto), one a request
in their order, each call, a plan, an advance or an extraction, answered on its
own, and a call that fails with its error.** The Rust runner calls types as
Bazel actions with protos in and out, as the runner's work is declared today
(proposals/done/measurements.md, "The runner, in Rust from the start").
Measurement types stay the user-facing Python API, which a user writes without
compiling code, by the user's decision of 2026-12-10
(proposals/done/loops_inside_blocks.md, decision 5). The framework takes on part
of a measurement only for a reason of that measurement's own, not to make a
type's Python smaller (decision 8): a break's two injections run in one
simulation, and Tian's combination of them is exact arithmetic beside the cut,
tested once in Rust, so the framework returns T and BrokenLoopGain's Python
turns it into figures. A plan's request holds the instance's parameters, packed
by their type's name, and its fixture's name, of the fixture views
(`Requests.views`, built by the runner with top-module nets, ground, voltage
sources and resolved probes) that the requests' file holds once each, as a Monte
Carlo population's samples measure on one; its response holds what the type
planned as data (`Planned.plans`, each a `Simulation` of analyses, probes and
drives) and of a search its state, compiling nothing. The runner gathers each
type's round's plans, each call's against its separate `CompileInputs` file
(holding full `Fixture`s, per-call `(id, fixture, condition)` entries and the
block's choices of the simulator's estimates — never passed to any type's
program), into the stage's file of simulations, passing `done` and `error`
responses through, which the stage's compile action compiles with the PDK's
compile program, so that solver actions run as they do and compilation is cached
apart from each type's calls (proposals/done/measurement_api.md, steps 1, 3 and
4; proposals/done/pdk_packages.md, step 6); a simulation that doesn't compile
fails the round in the compile program's words, naming its call
(ledare/toolbox/ngspice/docs/decisions.md, "The compile program compiles a
stage's file of simulations, ..."). In-process callers
(`ledare/spec/data_run.py` and `ledare/spec/measurements/framework/measured.py`)
compile a type's plans with the same program, each call's simulations alone, a
simulation that doesn't compile its call's `Response.error` (`compile_rust.py`'s
`compile_responses`, on `kernel.py`'s bindings of the driver of the PDK's two
programs, `sim_driver`; proposals/done/pdk_packages.md, "In-process callers").
An advance's, extraction's or show's request holds the last stage's decoded
results (`AnalysisResult` of `sweep`, `voltages`, `currents`, `probes`,
`output_noise`, `input_noise` and required `ground`), which the runner decodes
from each analysis's plot, its Arrow file in the session's result, found through
the stage's index by the labels of the simulation's bindings
(`spec_decode::stages`' `decoded`), finding each vector's position in the plot
and reading no value but a break's two runs', of which it computes the loop gain
there ("A request of a type's calls has one form of a result, ..."), of every
caller alike: an extraction's, an advance's or a show's (which the spec view's
`figure_requests` writes), and the framework's (its decode extension, for the
in-process callers and the test facade, "A request of a type's calls has one
form of a result, ..."); and `measurement_type.Result` converts each requested
series to a read-only NumPy array lazily on read (requiring `ground` with no
fallback); the program checks the result as a bench's reading is checked: a
message of the type's result type whose quantities are of their fields'
dimensions. Each series names its vector (`Series.vector`, its position, from 0,
as `waveforms_read` numbers them) in the plot that its `AnalysisResult` names
(`Plot`: the set of models that its session simulated with, the session's
directory's name, of a member of a session of several the session's, the plot's
file's name there, as the stage's index names it, and its points), every series
of the analysis alike, and no path (*rejected:* a path in the request, whose
bytes would then depend on where the action ran), and holds no value, as a
result has one form ("A request of a type's calls has one form of a result,
...", below). The program reads `<dir>/<session>/<file>` of the first of its
results' directories of the session's set (`--results=<set>=<dir>`, repeatable,
as the runner's commands take them) that holds the session, its `session.binpb`,
which it doesn't read: a directory that holds no session of the name, or isn't
there, is passed over, and a session whose directory there lacks the plot is
refused (a stage's directory of a set holds the sessions of that stage's
requests, each its request's result, so that two that hold a session hold one
result, which the runner finds by its member's stage), so that a plot that a
stale result left without its session in an earlier directory is never read in
place of the session's (*rejected:* the first directory that has the plot's
file, which read such an orphan of the same points silently, where results'
directories may hold stale entries, ledare/spec/stale_results). It opens the
plot when the type first reads a value of the result, once for that result,
holding its file to the points that the result states, which give the series'
lengths until then, so that `repr` and the ground's zeros trust them and open no
file, and reads the vectors that the type asks for alone, through the API's own
extension, `_plots` (ledare/spec/measurements/plots_extension.rs, on the crate
`measurement_plots`, plots.rs, and `waveforms_read`), each vector's values as
bytes that `Result` makes the NumPy arrays of, a complex vector's
`real + 1j * imag`, to the bit of the tests' own reader of raw plots
(`plots_test`); `Result`, `results_of` and `respond` take the reader as an
interface, `measurement_type.PlotReader`, of which `_plots.Plots`, of files, is
one, and `_plots.MemoryPlots`, of memory, which a caller in the type's own
process gives, the other ("A request of a type's calls has one form of a result,
..."); two results that name one plot each open it (*rejected:* a cache of
opened plots for the program's run, which would keep a map of every plot that
its calls read, many thousands of a pool's, until it exits). A result is equal
to another where their shapes and their values are: what their messages hold but
their plots and their series' vectors, their ground, each series' presence, the
names and order of their nets, sources and probes and a series' fields that this
program doesn't know, as protobuf compares them, then each series' values bit
for bit, NaNs of the same bits equal and zeros of other signs not, as protobuf
(upb) compared the doubles of a result that held its values
(`measurement_type._equal`, `plots_test`); two that name one plot of equal
readers with alike messages are equal without a read where their plots keep
their values (`in_place`: of directories whose files are kept as they are, as a
program's are, or of one reader of memory, which never replaces what it holds;
two results of directories read by copies may have copied a file that changed
between them, and are compared by their values, as are two of other readers),
and otherwise a result's values are read of its plot, which raises what a read
raises. *Rejected:* equality by how a result is given, its message and its
directories (a type that compares results, or `Results`, whose dataclass
compares them, would pick another extraction or plan another stage once the
runner named plots, where two analyses' plots hold the same values in two
files). A request holds a plot's name rather than its values because a request
of a type's calls is one protobuf, which can't pass 2 GiB, and a downstream
block's long transients passed it after every simulation had run; and its
values, copied, were a second copy of the plots in the disk cache, where a
series of numbers that a program reads a part of is an Arrow IPC file, which a
protobuf names ([decisions.md](../decisions.md#language-and-formats), "Protobuf
for Ledare's own data formats."). A plot read through a map of its file in place
is sound only while nothing modifies or truncates the file, and a name in a
directory may be a link to a file elsewhere, as every input of a Bazel action is
in its sandbox, so `_plots`' `Plots` reads each plot of a private copy of its
file (`waveforms_read::private_copy`, which the runner's `Stages::session` makes
too where it reads copies) but where its caller says, by `in_place`, that no
file reached through its directories, whatever links lead to it, is modified or
truncated while it reads them, and maps it in place; `serve` alone says it, of
the directories of the program's command line, whose caller the program's
contract holds to that promise, which a Bazel action's inputs meet, links and
all, and a caller that isn't an action meets with directories that it made and
keeps, or copies; `Plots` says why where it calls the unsafe constructor, as a
Rust program's `main` does; and `_plots` is private to the API, which a type's
code may not import or name as an attribute, of `measurement_type` or of a
`Result` (its purity test, "A type's modules are block code, ...", below, which
detects mistakes and is no boundary: reflection gets past it, and so does Python
that it doesn't check, as it gets past the decode extension's `in_place`; the
promise rests on `serve` being the reader's one caller that says it). What a
result names wrongly, a name that isn't one directory entry's (refused before
anything is read), a vector past the plot's, a file of other points or of no
bytes, or a session that no directory holds or whose directory lacks the plot,
is the call's error (a `ValueError`), in words that name the session and the
file as the request gives them and no path of the machine's; what the filesystem
fails to give, or anything but a regular file where a plot's is, which it
refuses before it opens it, and again of what it opened, opening without waiting
(`O_NONBLOCK`), so that a FIFO blocks no program, is an `OSError`, which `Plots`
keeps, so that the program fails of it, writing no responses, whether the type
let it go, raised another error on it or swallowed it, as `is_transient` follows
an error's context as well as its cause. What ngspice read back of Ledare's
estimate of each finger's stress, which the solve program records of each
session (`SessionResult.records`), the runner holds to what the netlist states
before it decodes and gives an advance or extraction its results: a type's
program reads neither a PDK's coefficients nor ngspice's raw plots, and of the
solve program's Arrow plots, the vectors that its results name alone. An error
names files by their paths in the runfiles, as a report's does, and an OSError
or a MemoryError fails the program, so that a response is the same wherever it
runs and Bazel caches no fault of a machine. A search's advance names the stage
that its results are of, from 1, and the program refuses one from past the
type's `max_stages`, or one that plans a stage past it, naming the type, the
request and the stages; the runner holds a search to its `max_stages` too, apart
from the pools' capacity, as a sign-off planner holds a measurement to its own
and to the stages that a pool allocates (ledare/signoff/measure/prepared.rs).
The macro makes `name_program`, the program, of the type's module, which ends
with `program.serve(TheType())`; `name_library`, which tests import;
`name_py_pb2`; and the description and the purity test (below). A type is tested
as its program, which harness.py launches and reads responses from without the
runner (tests and standalone callers build views and decode solver results
through `framework/decode.py` and compile plans through
`framework/compile_rust.py`'s `compile_responses`, with the PDK's compile
program, before giving `harness.py` requests), and a type that a bench's
measurement is ported to is held to the bench's requests to the byte and its
readers' figures to the bit, or the port's MR names what moved. Until
measurement_api.md's step 1, this entry rejected: the type's analyses as the
response, which the runner lowers (a program of the netlister's own beside the
types', until it is ported). *Rejected:* Python embedded in the runner through
PyO3 (the proposal's); a type in Rust, with a harness of its own, a Rust
counterpart of `program.serve` and a form of the macro that builds it (a user
would compile code to write a measurement; the user's decision 5 of 2026-12-10,
which also rejects a Starlark language of measurements, which would have to
reinvent numpy); a run per instance (a Python's start and its imports each);
compiling decks inside each type's program (couples every type's action cache to
the netlister and keeps deck compilation inside every type's closure); the
session's whole result given to an extraction (a Monte Carlo session's holds
every seed's, of which the plan's session names the instance's, and a test that
gives a type a bench's results gives the plots that it reads, as the AC analysis
of the OTA's loop without its operating point); `google.protobuf.Any` for the
parameters and the result (`Packed` holds the same, a type's name and its bytes,
as a plan's `WorkflowState` does).

**A request of a type's calls has one form of a result, which names each
analysis's plot and holds none of its values, whoever makes it, but the one
series that no plot holds, the loop gain at a break, which it carries by its
values: what a caller in the type's own process must hold of the values it holds
behind the plots' reader, in memory, and a caller whose results cross into a
program's request keeps their files where the program reads them.** `Result`
reads the plot that a result names through a reader,
`measurement_type.PlotReader`, a `typing.Protocol` of what it asks of one:
`plot(set, session, file, points)`, a plot of `points` whose `vector(index)`
gives a vector's parts' bytes, `in_place`, whether two plots of one reference
hold the same values, and `failure()`, the machine's failure that a read met,
which fails a program; `results_of` and `program.respond` take one. The API's
extension has two: `_plots.Plots`, of a program's results' directories ("A
measurement type is a program of its own, ..."), and `_plots.MemoryPlots`, which
holds, of each plot that its results name, the vectors that they name, each its
parts' bytes as `Plots` gives them, refused as it is made where they aren't the
bytes of the plot's points, gives them as they are, copying none, and refuses
what it doesn't hold in `Plots`' words, a vector that the results didn't name as
one that the plot doesn't read (the crate's `Memory`, plots.rs); what it holds
is never replaced, a vector given twice of other bytes refused, so that two
results that name one plot of one reader of memory are equal without a read, as
two of directories read in place are and two of directories read by copies
aren't, and no read of it fails of the machine. A result reads a copy of its
message taken as it is made, which holds no value, so that a change to the
caller's message after changes neither what it reads, of the plot that it took,
nor what it compares. Both readers are `_plots`', which a type's code may not
name, but a type has no use for a reader of memory, which reads no file. The
in-process callers, `data_run.answered_alone` and measured.py's `simulated` and
`analysed`, and so the blocks' bench tests and characterization scripts, have a
call's stage compiled and solved by the PDK's two programs in a directory of
their own (`kernel.execute`), which the framework's decode extension reads
through the stage's index as `spec_runner extract` does, and of which it reads
the vectors that the results name, of the very plot that the reader opened and
found their positions in, once, as a program reads a plot (`waveforms_read`),
before the directory is removed as before (`_decode.simulation_results` with
`hold`, `stages::decoded_reading`, sessions.py's `simulated`); a stage's reader
serves its advance, and each call's last stage's, joined, sharing their bytes
(`MemoryPlots.joined`), the extractions, so that it holds what the values in the
requests did, a stage's until its advance and each call's last until the
extractions, and no more, and what a type reads in process is what its program
would read of the files. The measurement API's test facade (`testing.simulate`,
`simulate_plans`, `call`, `executed`, `measured` and `shown`), measured.py's
`measured` and `shown`, and the library's tests, whose results cross into a
program's request, simulate into directories that the framework keeps for as
long as the process lives, the process's one, made once under a lock at its
first use (decode.py's `Kept` and `kept_results`), each simulation's session
moved whole into a directory of its own in its set's, named by its request's
digest and apart from every other (`tempfile.mkdtemp` in its set's directory,
`Kept.keep`, each plot then named by that directory), beside its
`session.binpb`, which the solve program writes once and nothing writes again,
and which every call gives its program (`harness.run`'s `results`, each a set's
directory): nothing that a program maps is modified or truncated while the
process lives, the promise of `serve` that a caller that isn't an action keeps
with directories that it made; and nothing is reused, so that every simulation
runs, and is held to its read-back where its caller holds it, as before. The
facade's `results_of` and `plot_reader` read them in the test's process, of
private copies, and `results_directories` (`ResultDirectories`) exposes the kept
directories as read-only paths for tests that call `harness.run` directly (the
program maps their files in place, so callers must not modify or truncate them).
For synthetic results built from arrays without simulating, the facade provides
a single public helper, `testing.analysis_result`, which writes an Arrow IPC
plot and its `session.binpb` directly into the same `Kept` directories through a
small `testonly` Rust PyO3 binding (`//ledare/sim/waveforms:writer_extension`,
`ledare.sim.waveforms._writer`, wrapping `waveforms_write::write_columns` with
`File::create_new` so it refuses existing destinations and can never truncate a
mapped file) and returns the named `AnalysisResult` (naming `0_0.arrow` and
`Series.vector` positions). The returned protobuf is constructed and validated
(including UTF-8 serialization) before touching disk, and each synthetic session
is staged in a directory outside `kept.results` and published into place
atomically with `os.replace` once both `0_0.arrow` and `session.binpb` are
written, so no reader can observe a half-written fixture and any failed call
(including invalid UTF-8 strings such as lone surrogates or I/O errors) leaves
nothing published or behind in the kept directories. Plot metadata follows
ngspice's conventions for the plot's name, the sweep's vector at index 0, a
net's `v(<net>)`, a source's `i(v<source>)` and a noise analysis's spectra, and
no others: the vectors after the sweep are in the order that the test gives
them, not the order in which ngspice would save the same circuit's, and a net
named as one of ngspice's own vectors, as `time`, is `v(time)` too, which no
reader minds, as the returned result names each vector by its position
(`testing_test` holds the names and kinds to real ngspice plots', and the
sweep's place and the spectra's order alone of their order). By analysis kind:
`DC transfer characteristic` with sweep `v(v-sweep)` of kind `voltage`, refusing
a net named `v-sweep`; `Noise Spectral Density Curves` with `inoise_spectrum`
before `onoise_spectrum`, both of kind `voltage-density`; `AC Analysis` complex
as a whole; `Transient Analysis` with `time`; except that a synthetic `"op"`
plot keeps a 1-point `v-sweep` vector at index 0 whereas ngspice has no separate
sweep on an operating point (putting its first saved voltage at index 0), so
`Result.x` and zero-net operating point fixtures work uniformly. A synthetic
plot is real or complex as a whole (an AC plot stores every vector complex, the
sweep included, with `+0.0` imaginary parts for real inputs, as ngspice writes
it); probe keys are `(*inside, net)` tuples of at least two strings so dotted
net names are unambiguous; case-insensitive duplicate names and
ground/voltage/probe collisions are refused; NumPy inputs must be 1-D, unmasked,
and of a real integer (`i`/`u`), real floating (`f`), or (for complex analyses)
complex floating (`c`) dtype (refusing `timedelta64`, `datetime64`, masked
arrays, booleans, and object/structured arrays whose meaning would change
silently); and raw native float64 bytes are passed straight to
`waveforms_write::write_columns` so float64 parts are stored bit for bit in the
Arrow file (real plots read back bit for bit through `Result`, while complex
plots apply `Result`'s existing `real + 1j * imag` arithmetic identically in the
test's process and in a program subprocess, matching ngspice plots).
Deliberately, the helper cannot express malformed shapes that a result that held
its values could — a sweep of a different length from its series (such as a
sweep shorter than its series), mixed real and complex series in one analysis,
or one noise spectrum without the other — because none of those corresponds to a
valid solver plot. The returned `AnalysisResult` reads identically in the test's
process (`testing.results_of`, `Result(..., plots=testing.plot_reader())`) and
in a program subprocess (`testing.call`, `harness.run` with
`testing.results_directories()`). Its limits: it lives until the process exits,
every session simulated or built staying on disk until then; the process that
made it alone removes it as it exits, so that a hard exit leaves it behind, and
a child forked of that process that outlives it loses it; and the results that
`simulate`, `simulate_plans`, `executed` and `analysis_result` give are readable
in that process alone, through the facade's `results_of`, `plot_reader`, `call`,
or `harness.run` with `results_directories()`, so that they can't be saved and
read in another process. The fields that held a series' values, `Series.real`
and `imaginary`, went once nothing filled them: every request that Ledare makes,
its in-process callers' and the test facade's among them, named plots, and every
test that built a result by hand built it with `analysis_result`; the message
was a store for waveforms that nothing used, which every reader still handled
and every test held alike. Their numbers and names are reserved
(protocol.proto), never to be reused, and `Result`'s branch that read them went
with them, its checks of a result that held its values and the parts of its
equality that compared one form to the other, as did `results_of`'s and
`respond`'s results that needed no reader: a result without a reader is an
error, refused after what its message holds wrongly, and a request that gives no
analysis result needs none. A result names its plot (`AnalysisResult.plot`,
which `Result` requires) and each series its vector, whose explicit presence
`Series.vector` keeps, so that a series that names none is told from one of the
plot's first vector and the first vector is written, as every request has
written it, so that no request's bytes moved. A message that an older Ledare
wrote holding values reaches this one with them as fields of `Series` that it
doesn't know: `Result` refuses a series that carries a field that `Series`
reserves, whatever else it holds or names, a vector among it, as the older
Ledare refused a series that held values and named a vector, so that such a
message is never read as a result of no values or as its plot's; it names the
first series that carries one, in the order in which it checks them, the sweep,
the nets, the probes, the sources and the noise spectra, before any other of the
faults that `Result` finds of the message itself before it asks its reader for
anything, no ground, no plot, a series that names no vector, and then no reader,
saying what it carries and that an older Ledare held a series' values there,
which Ledare no longer reads (`plots_test`, packed and unpacked, in process and
by a type's program); what only the reader refuses, as a plot's session's name
that isn't one entry's, comes after those, so that a result without a reader
says so first. Scanning every series costs a few hundred nanoseconds a series,
about 230 ns measured on the pinned protobuf runtime (23 ms for 100,000 series),
whatever the series' lengths, as it reads no value. What the tests of the form
that held values protected, they hold of named results alone (`plots_test`):
each reader's values, in place, of copies and of memory, bit for bit to the
tests' own reader of raw plots (raw_testing.py), of a plot that repeats a name,
a complex plot and a noise analysis's, signed zeros, infinities and NaNs among
them; equality by shape and by bits, of pairs of results of two sessions of
plots of the same values, the second's each a place on, so that their series
name other vectors, and of two plots of one value at swapped positions, where a
vector's position that reached the shape would make them unequal; a series'
field that this program doesn't know; a program's reading of the mismatch
models' sessions of their own directories; and a call answered in process
through memory as its program answers through files. The runner's decode tests
hold what a type reads to the plot's values through values of their own,
compared by their bits. The reading and plot-writing are Rust extensions, and
the Python added is the reader's interface, the glue that gives a reader where
values went, and the test-only facade; the fields' removal took Python away. At
the change, on one machine: the OTA's and the StrongARM's sky130A pools and
verification views, reports, extraction, advance and show requests and responses
and view outputs, 3,031 files, were the same bytes; the in-process responses of
the StrongARM's systematic offset's search, the OTA's AC frequency response's
two calls and the mirror bank's and the double tail's transients were the same
bytes; and the in-process path's peak resident memory beyond its set-up, the
median of three runs, went from 19.9 MiB to 8.4 MiB of the StrongARM's search,
21.3 MiB to 7.3 MiB of the double tail's offset, 4.8 MiB to 2.8 MiB of the
mirror bank's output step and stayed 2.5 MiB of the OTA's AC calls. At the value
fields' removal, on one machine: the same pools', reports' and views' outputs,
before layout and after it, 3,089 files, were the same bytes, no simulation
running again; and the in-process responses of the StrongARM's systematic
offset's search and the OTA's frequency response's two AC calls were the same
bytes. The loop gain at a break, T, is computed, not a vector of a plot: of a
simulation that breaks a loop, the runner's decoder combines its two runs' plots
by Tian's method (ledare/sim/compile/broken.rs;
[netlists and simulation](netlists_and_simulation.md#the-simulator), "A break
moves a device's terminal onto a node of its own, ..."), and the analysis's
result carries T's values (`AnalysisResult.broken`, a `Computed` of its real and
imaginary parts, as many as its plot's points), beside its sweep, which names
the first run's plot, and no net's, source's or probe's series, as no type reads
a run's vectors. The reasons that a result holds no value are of the plots' own
vectors, of any length, a transient's among them: a request can't pass 2 GiB,
and a value copied is a second copy of a plot in the disk cache. T is neither:
it is an AC analysis's, of as many points as its decades and its points a
decade, 16 bytes a point, some 3 KB of 201 points, 0.7 MB of fd_ota's 225
conditions, and no file holds it. The decoder computes it in every caller alike,
the runner's and the framework's decode extension, which calls the same decoder,
and so a caller in the type's own process gives it in the message too, its
reader of memory holding the first run's sweep alone. `Result.broken` reads it,
`real + 1j * imaginary` as a plot's complex vector reads, a result whose parts
aren't one a point of its plot refused as it is made; and two results compare
its values bit for bit, as they compare a plot's, not as protobuf compares the
message's doubles (`_computed`; proposals/done/loops_inside_blocks.md, step 2).
*Rejected:* T in a plot of the runner's own, which the result would name as it
names the solver's (no solver would have written it; it would sit in a results
directory of the runner's actions, given to every type's program and view; and
the in-process callers' reader of memory would hold a vector of no plot); the
value fields kept for the in-process callers (the reader of memory serves them,
holding the vectors that their results name as the values in the requests did;
the fields would have kept the message a store for waveforms that no build uses,
two forms that every reader handles and every test holds alike, and the runner a
second decoder, `Form::Values`, for them alone); the value fields kept for tests
that build results by hand (`analysis_result` serves them, of plots that a
type's program reads as it reads a simulation's, in the test's process and in a
program alike); the value fields deleted with their numbers free to reuse (a
message that an older Ledare wrote would read its values as whatever field took
their numbers); a series that carries a reserved field beside its vector
accepted, the field refused only where the vector is missing, as no Ledare wrote
both (it would read the plot's values in place of the ones that it carries, and
compare unequal to a result of the same values that carries none);
`Series.vector` of implicit presence (a request's bytes would lose the first
vector's number, and a series that names none would read as one of the first
vector); the callers' temporary directories kept until the extractions, for a
reader of files (every session of a batch, a search's every stage's, on disk at
once, where the vectors that the results name are what is read); a reader of
memory for the test facade (its results cross a process boundary inside a
request, which a program reads of files alone); a separate `MemoryPlots`-based
synthetic helper alongside a file-based one for subprocess tests (two public
APIs for a type's author to choose between, where the single Rust-writer-backed
`analysis_result` serves both in-process and subprocess tests identically at
negligible cost); writing synthetic plots via `session_testing.write_session`
and `waveforms_from_raw` (spawns a subprocess per plot, adding avoidable wall
time to tests that construct dozens of synthetic transients, and round-trips
through ngspice raw format); dotted probe path strings on `analysis_result`
(ambiguous between a nested instance `("DUT", "X1", "mid")` and a dotted net
name `("DUT", "X1.mid")`); writing synthetic plot files directly into
`<kept>/<session>/` without staging (leaves a window where a concurrent reader
or failed write could expose an incomplete session); the reader of memory in
Python (the same lines in the language that the repository moves away from, and
the file reader's refusals' words a second time); one reader of memory for all
of a call's stages (a search's earlier stages' vectors held until its
extraction); a kept session reused by its request's digest (the digest that a
plan records holds neither the models' root nor the deck as it is simulated: one
deck simulated with two models' roots, of a source of 1 V and of 2 V, read 1 V
of both, and a deck changed to text that ngspice refuses under its plan's digest
read the old result, where each fails or reads its own simulated afresh; and the
read-back was held only of the first), and so a session written in a directory
of its own and moved into place, of which a second write of the request was
dropped; the kept directories made once of each first use (`functools.cache`,
which two first uses at once each run, so that one simulated into directories
that the other's reader wasn't given); the vectors read of the plot opened again
after the decoder had found their positions (of directories read by copies, a
plot replaced between of the same points and reordered vectors gave another
vector silently); T written into a plot of the runner's own, which the result
names as it names the solver's (a plot that no solver wrote: the runner's
actions that write requests would write a results directory of a set of their
own, which every type's program and view action would be given beside the
solver's, and the in-process callers' reader of memory would hold a vector of no
plot, for a series that fits in a request many times over); the two runs'
vectors named and T computed by the type (the user's decision 8 of 2026-12-10:
the arithmetic that has to be exact is tested once, in Rust, beside the break).

**A probe's result of a voltage at a terminal or a port names the vectors of the
nodes that it reads, each with its weight, and `Result.v` gives their weighted
sum, in their order; no plot of the runner's own holds the mean
(proposals/done/names_and_terminals.md, step 5, "How it reaches a type").** A
simulation's readings (`Simulation.readings`; netlists_and_simulation.md, "A
voltage at a device's terminal or an instance's port is a reading of weighted
nodes, ...") reach a type as its probes do, and the pool gate holds each node
that one reads and its weight as it holds a probe's (`held::meant_bindings`),
each node named by the deck's own connections where a look's meter carries it up
(`Deck::node_vector`), and, of a reading of a terminal that a look's meter
meters too, each occurrence of the terminal named by the node that the deck's
own card of the occurrence joins at the terminal, the meter's negative side
(`Deck::terminal_vector`), a pin that was on the testbench's ground too, as the
compile program binds it, a node of another terminal or a pin on the same net
staying the positive side; and its vector a column of each analysis's stored
plot but a noise analysis's, as the decoder, which refuses a result whose plot
lacks it, reads it of each, whatever the request's table names: a `ProbedResult`
of the path's instances and its part's pin, `inside = ["DUT"]` and
`net = "M1.g"`, whose `terms` each name a node's vector of the analysis's plot,
as a `Series` does, with its weight, a node of the testbench's ground naming
none (`WeightedSeries`, protocol.proto), and whose `values` is unset. The
runner's decoder writes them of the index's binding (`Bindings.readings`;
stages.rs, `Labels::readings`, `decode_analysis`), and so does the framework's
decode extension, which calls it and, for a type that reads in process, holds
each node's vector in memory beside a probe's (`named_vectors`).
`Result.v(net, inside)` of a reading's key gives the weighted sum (`_weighted`):
each node's real and imaginary parts apart, times its weight, summed in the
terms' order from the first term that has a vector, then made one complex array
as a plot's parts are; so a reading of one node of weight 1, as every reading
before layout is, is that node's vector bit for bit, and a reading whose nodes
are all on the ground is zeros, as the ground's net is. A reader in Rust that
sums the parts alike agrees with it bit for bit on the summed real and imaginary
parts, before they are made complex: the complex array is `real + 1j * imag`, as
rawfile.py's reader made a plot's (`_values`), whose multiplication by `1j`
turns an imaginary part of `-0.0` into `+0.0`, a legacy of that reader, where
the parts keep its sign. A type's code is as it was: it binds a `ledare.Probe`,
plans the role's path among its probes, and reads
`result.v(probe.net, inside=probe.inside)`; its program carries each probe whose
fixture's view marks it a reading (`FixtureView.Probe.reading`, which the
runner's planning sets) among the simulation's readings (protocol.py,
`simulation_proto`), so that what the type planned crosses to the compile
program unchanged but for the list it is in. *Rejected:* a plot of the runner's
own that holds the mean as a vector of its own, apart from the solver's, whose
vectors' names stay the lowered deck's alone (netlists_and_simulation.md, "A
vector is identified by its plot's role, its quantity and its path; ..."): a
result names one plot, so every plot of a call that reads a terminal would be
copied whole beside its mean, into a directory that every reader of a result
finds, a type's program's results' directories, an in-process caller's plots in
memory, the views and a look's tables, each a reader of plots of a second kind;
and the views, which read the solvers' plots, would show the mean apart from the
nodes that make it. The weighted form keeps the plots as the solvers wrote them,
adds one field to the protocol, and lets each reader that needs the mean, the
framework, a look's tables and the views, take it of the vectors that it reads
already.

**The measurement API is the package `ledare/spec/measurements`, self-contained
and public: its Python uses nothing of Ledare's but generated messages, the
quantity library and its own extension of the plots' reader, anyone may declare
a measurement type, and what isn't the API lives below it, Ledare's types in
`library` and the framework's code in `framework`.** The API's own targets
(`:measurements`, `:analysis` and `:harness_library`) carry the API, the
quantity library (`//ledare/quantity`: quantity.py, its extension, the crate,
its protos and its registry), the plots' extension (`:plots_extension`, which
links the API's crate `measurement_plots`, `waveforms_read`, the format's names
of `waveforms_write` and Ledare's literals, `//ledare:literals_rust`, for its
words; "A measurement type is a program of its own, ...", above), generated
messages and numpy, and nothing else of Ledare's, so that the deck compilation
and the reading of results, which are the framework's, could be ported to Rust
without touching a type, and an edit of them reruns no type's call; a type's
author imports the API by the package's own name, and the protocol's messages,
the harness and the macro keep their labels (the lead's decisions of 2026-11-29:
"Anyone should be able to declare measurements.";
proposals/done/measurement_api.md, Decided 7 and 10). The plots' extension is
the API's, in its package, rather than the framework's decoder's or
`waveforms_read`'s own binding: a type's program reads a plot that its request
names, which the framework's decoder, private to the framework and linking the
runner's crate, may not be in the closure of, and a binding that any Python
could give a path to would map files that no caller promised to keep. A type's
program carries the API, the type's own code and what its `deps` give it, which
its purity test holds ("A type's modules are block code, ...", below): of
Ledare's, beside the API, only the bindings that the macro generates of its
parameters' and its result's protos, which types may share (OpenLoopResponse's
result is `:gain_proto`), circuit.proto's generated messages, and the helpers
that the library's types share (`library/gain.py` and `library/comparator.py`,
as OpenLoopResponse's program carries `:gain`), never the framework, the
simulator but its plots' reader, the schematic or a PDK (`programs_spec_test`
and `programs_link_test`, below). The measurement API and test harness
(`ledare/spec/measurements`), Ledare's library of types
(`ledare/spec/measurements/library`), and the framework's deck compiler, decoder
and in-process test helpers (`ledare/spec/measurements/framework`) live in three
packages. Declaring a measurement type is public:
`ledare/spec/measurements/measurement.bzl`, the API's targets in
`//ledare/spec/measurements` (`:measurements`, `:analysis`, `:harness`,
`:harness_library`, `:roles_proto`, `:roles_py_pb2`, `:figure_py_pb2`,
`:protocol_py_pb2`, `:description_py_pb2`), `//ledare/lint:purity`,
`//ledare/quantity` (`:quantity_proto`, `:quantity`) and
`//ledare/circuit:circuit_py_pb2` are `//visibility:public` (leaving internal
raw `proto_library` targets at `//ledare:internal`), proven by
`//framework_tests/public_api` declaring and running a type outside
`//ledare:internal`. A separate `testonly = True`, `//visibility:public`
subpackage `//ledare/spec/measurements/testing` provides a narrow facade for
unit-testing custom measurement types (ideal testbenches, fixture views,
compiled program calls, and ngspice simulation) so measurement unit tests live
beside their measurements in `blocks/` and downstream modules without exposing
`framework/`, `sim/`, `pdk/`, or `schematic/` directly or compromising the
purity of `//ledare/spec/measurements`. Two tests hold the boundary at analysis
time: `api_allowlist_test` (`allowed_dependencies_test` in
`ledare/dependency_test.bzl`, with its `expected = True` self-test
`api_allowlist_found_test` asserting exact `expected_disallowed` reporting on
two dedicated zero-dependency disallowed targets — `//ledare/lint:purity`
outside the allowlist and `framework:allowlist_subpackage_fixture` in a
subpackage beneath `ledare/spec/measurements`) enforces that every
main-repository target in the transitive closure of `:measurements`, `:analysis`
and `:harness_library` is a `proto_library` or `py_proto_library`, in the exact
packages `ledare/spec/measurements` or `ledare/quantity` (never a subpackage),
or one of the explicitly listed targets: build tooling (`//tools/buffa:codegen`,
`//tools/proto:binary_proto`) and the crates that the plots' extension links
(`//ledare/sim/waveforms:reader`, `:writer` and `//ledare:literals_rust`);
beside it, `programs_spec_test` (`ledare/spec/measurements/BUILD.bazel`) forbids
files owned by named targets (`//ledare/spec`, `//ledare/spec:conditions`,
`//ledare/pdk`, `//ledare/circuit`, `//ledare/schematic`,
`//ledare/schematic:parts`, and two simulator targets: `//ledare/sim:kernel_lib`
and `//ledare/sim:rawfile`) plus files under `ledare/schematic/` and
`ledare/spec/measurements/framework/` from `:measurements` and Ledare's 16
library programs, guarding what the macro and the types' BUILD files add so that
edits of those targets rerun no type's actions; and `programs_link_test` holds
what they and the plots' extension link, which no runfiles show, as
`compile_rust_cell_devices_test` holds the deck compiler's: no target of
`ledare/spec/measurements/framework`, `ledare/spec/runner` (`spec_runner` and
its decoder, `spec_decode`) or `ledare/toolbox` (the solver's kernel and the
deck compiler), nor the crates of the runner's decoder, the deck compiler and
the solver, or `//ledare/sim:kernel_lib` or `//ledare/sim:raw_plot`, each of
which a test of the test, `programs_link_found_<part>_test`, shows a fixture to
reach by its label: the framework's decoder the decoder's crate and `raw_plot`
through the extension `_decode`, its deck compiler's wrapper `sim_compile`
through the toolbox's `_compile`, and its sessions the kernel's library and the
solver's crate through the kernel's program in that library's data. *Rejected:*
proto messages alone, the runner giving each parameter in its field's unit (it
would rewrite the types' 159 `value_in` calls, and leave results, and standalone
callers that edit a call's parameters, without the library's conversions); a
forbidden list for the API, a `no_target_test` or `no_dependency_test` that
names ledare/sim, ledare/schematic and ledare/circuit (it lets in any library of
Ledare's that it doesn't name); the API's library of restricted visibility
(anyone may declare a measurement, and visibility bounds who uses a target, not
what the target uses); the API in a package below,
`ledare/spec/measurements/api`, beside the types (the public API would sit under
a subdirectory while Ledare's own types held the package's name).

**A measurement type holds no state between calls: a call's outcome is its
request's alone, and nothing of the type's instance, its class or its module
carries what a call changes; a search's state crosses in its request
(`WorkflowState`), as the protocol carries it.** A type's program makes one
instance of its type and answers one file of calls with it (`program.serve`),
the calls of one round of one check; a call answered in process is planned and
advanced each by a fresh instance of its class (ledare/spec/data_run.py,
`answered_alone`), as its program answers a file. So a call answered by an
action, in a script, or after another call in the same process gives the same
response, as an action's key holds its requests alone. The types that exist keep
none. The in-process sweep answered each round's calls of a type with a fresh
instance (`answered`), in a process that checked one variant after another,
which a test held, until both went at proposals/done/bazel_sweeps.md's step 3.
Module or class state that no call changes, as a type's messages or constants,
is no state. *Rejected:* one instance for a sweep's whole run (a note that an
instance kept would reach another round's or another variant's calls, where an
action's never could); a fresh instance for each call (the program answers a
file with one, and a type's constructor takes nothing, so the two can't differ
but by state, which a type mustn't hold).

**A simulation drives its fixture's sources otherwise than the fixture only by
its drives, each a source of the testbench's own module, by its element's name
or by the `ledare.Source` role that binds it, and its whole value, DC, AC and
waveform, as circuit.proto's `SourceValue` holds an element's
(`measurement_type.py`, `Drive`); the drives cross the protocol in the plan
message (ledare/sim/compile/compile.proto, `Simulation.drives`), and the deck
compiler applies them to a copy of the fixture, its top module named by its
content as `Netlist.build` names a testbench's, before compiling that through
the simulator.** A search's stages measure one fixture driven otherwise in each:
every stage of the StrongARM's decision threshold and regeneration offset, and
of the double tail's regeneration offset, is its bench's one clocked fixture
with its inputs' sources, VINP and VINN, at the stage's differences, a cycle
each, piecewise linear, and a transient of as many cycles, the threshold's last
stage two such simulations of its two scans; so a type's plan and advance give,
a stage each, simulations of the fixture that drive VINP and VINN, and its state
what the search found, and each such simulation compiles to the bench's request
to the byte on both PDKs (each port's types test, which planned them by the
types' programs and advances, until its switch). A drive holds its value's
bytes, so that what made it can't change it, and one simulation drives a source
once; a drive of what the testbench's own module lacks, or of an element that is
no independent source, is the call's error in deck compilation; the measurement
API's `Op` constructor has no `sources` parameter so a type can only drive
sources through `drives`. Each simulation's copy is its own, so that two of one
stage, and two instances on one fixture in one file, are as each would be alone
(ledare/spec/measurements/program_test.py); the runner writes the base fixture
into the stage's file of simulations from its separate `CompileInputs`, which no
type sees. Until measurement_api.md's step 1, this entry rejected: the drives in
the protocol, for the runner to apply (the netlister, which applies them, is in
the type's program until it is ported). *Rejected:* a type that changes its
fixture's sources (a stage's simulations are compiled after its plan returns, so
every one would see the last change; the deck compiler compiles from the
requests' fixture, which no type sees, above); `Op(sources=...)` and other
commands that set a source in the deck (a waveform isn't a DC value, and a
simulation's drives already give each its whole value); a fixture for each stage
(a bench would declare the search's stages, which only its advance knows);
applying drives inside the type's program (keeps netlisting and deck compilation
inside every type's action); a drive's value, and a source's in the fixture's
view, as a message of the protocol's own (the deck compiler would convert it to
`SourceValue`, and a test would hold the two alike, for a name:
proposals/done/measurement_api.md, Decided 2).

**A type's simulation may carry a name, which travels with the stage's
simulations to their readers and is in no deck and no request.** What a call's
simulation 3 is, code 7 or the level at 3.06 V, only its type knows, so a type
states it as it plans the simulation (`Simulation.name`, optional,
`measurement_type.py`). The program writes each stage's names beside its plans
(`Planned.names`, protocol.proto), none where the type named none, so that a
type that names nothing writes its responses as before, and refuses an empty
name and two simulations of one stage of a call of one name (protocol.py,
`planned_proto`); the runner, and an in-process caller of a call alone, carry
each name into the stage's file of simulations (`StageSimulation.name`,
ledare/sim/simulations.proto; `stages::names`, `gathered` and `stages::alone`),
refusing names that aren't one a plan or two alike there too, and
`stages::Simulated` gives it to every reader of a stage. The PDK's compile
program decodes the stage's file, the name with it, and ignores the name as it
lowers each simulation: the name is no field of `ledare.sim.Simulation`, which
it lowers, so a named stage compiles to the unnamed one's requests, index, state
and plots' markers to the byte (batch_tests.rs,
`a_simulations_name_changes_no_request`; the runner's and the program's tests).
The file is the compile action's input, so naming or renaming a simulation can
run `LedareCompile` again, and the planning rounds and readers after it, while
every solver action, keyed by its request, is reused: a name simulates nothing
again. The pool gate holds this: it lists each stage's file of simulations also
by the digest of the file decoded with every name cleared
(`unnamed_simulations_sha256`, ledare/spec/gate/gate.proto), and `compare`
reports a file that differs only there apart and passes it, while any other
difference of the file fails. A base listed by an older tool has no such digest;
the file's own digest there, of a base of no names, equal to the other listing's
digest with names cleared passes too, and where neither listing has it, any
difference fails; the older tool's `compare` refuses a listing with the new
field, so a comparison with a listing of this tool uses this tool
(docs/internal/simulations.md, "Comparing pools across commits"). The
StrongARM's decision threshold names its scans and the current DAC's transfer
and transition their codes, and their pools compare with no request, plan or
index that differs (proposals/done/looks.md, step 10). A look reads the names:
`plots.arrow` gives each plot its simulation's name, and a query's `named` keeps
the plots of the simulations so named ("A look's tables are a directory of Arrow
IPC files, ...", below; proposals/done/looks.md, step 10). *Rejected:* a name in
`ledare.sim.Simulation` (the compile program's input, which would then have to
leave it out of the request by a rule of its own, of every PDK's program); a
name in the deck, as a comment (every request of a named simulation would
change, and its sessions simulate again); names of a look's own (a look can't
know what a type chose a simulation to be); a stage's position alone (what a
reader of a call's plots must then know of the type's code); a gate that fails
on any change of a stage's file (a name, which no compile program reads, would
hold every type that names its simulations at the merge); a gate that ignores
the file of simulations (a change of what is compiled that leaves the requests
alike, as a fixture's position, would pass unseen).

**`ledare_measurement` makes a type's description at build time,
`<name>_description`, its program run with `--describe`, a
`ledare.measurements.Description` (description.proto) of its parameters' and its
result's messages' full names, their files and every file that they import (a
FileDescriptorSet), whether it searches and its `max_stages`, and its roles,
each its field, its message's full name and whether it is repeated; and gives
it, with the program and its name, as a `LedareMeasurementInfo`, which `name`
gives too, by which a bench names the type in its `deps`.** It is a file of its
own, apart from the calls of protocol.proto, as its files are descriptor.proto's
messages, which no crate of buffa's names, and the runner writes the calls
through a crate of protocol.proto ("The runner"). The format's type checker and
the runner read a type there before anything simulates, as a Rust program can't
read a Python class's attributes, and a type's schemas are its messages, which a
proto_library holds among others (the user's decision of 2026-11-18,
proposals/done/measurements.md, "The user's decisions", 5); the program
describes its type from the class that it serves, so that the description can't
disagree with the type. A type whose program can't describe itself, as a search
whose `max_stages` isn't a positive int, fails to build. *Rejected:* the
messages' names as arguments of the rule (a second statement beside the class's,
unchecked); the description asked of the program when the runner first calls it
(the checker reads a bench before anything runs).

**A block's own measurement types live in its `measurements/`: each type's
module, its proto and its tests, which the block's BUILD.bazel declares with
their paths, as a block's parameters and requirements live in `parameters/` and
`requirements/` without a BUILD file of their own.** A block's folder is then,
at its top, its BUILD.bazel and README, its proto, its schematic, its layout,
its `.bench` and `.spec`, the code that runs its bench (`bench_calls.py`,
`characterize.py`) and the tests of the block and of its bench as a whole; and
beside them `parameters/` and `requirements/`, its parameters' and its uses'
files, and `measurements/`, its types, as Ledare's library types live in
ledare/spec/measurements/library (the user's decision of 2026-11-20,
proposals/done/measurements.md, "The user's decisions", 6), so that the folder
is taken in at a glance. The targets stay the block's package's,
`//blocks/ota:amplifier_swing`, so that no bench's `deps` and no label change;
the module is `blocks.ota.measurements.amplifier_swing`, a namespace package, as
Python's directories are without an `__init__.py` here, which
`ledare_measurement` derives from `src` and the spec of data records; a proto
keeps the block's package, `blocks.ota`, so that its messages' full names, and
the requests and reports that pack them by name, stay the same. *Rejected:* a
package of its own, `//blocks/ota/measurements` (its labels would change, and
the block's protos and its types' would be in two packages that depend on each
other's); a type's files at the block's top (a block of several types, the
current DAC's, mixes their six files with its own).

**A type's modules are block code, which its purity test holds, as a block's
code is held: `ledare_measurement` adds `<name>_purity` over its module, its own
helpers (`srcs`) and every application's Python source that they carry in their
runfiles (`<name>_purity_sources`, an aspect over `deps` and `data`): every
source .py in the `srcs` and `data` of a target of the main repository,
filegroups' among them, that a type's `deps` reach through their `deps` and
`data`, outside Ledare's framework, its tools and third parties' code (`ledare`,
`tools`, `third_party`), or test-only in them, a test's fixture; they are
checked by `ledare/lint/purity.py --measurement --package=<pkg>`, which allows
only pure standard-library modules, `numpy`, `scipy`, `google.protobuf.message`,
`blocks`, `ledare.circuit.circuit_pb2`,
`ledare.quantity.{quantity,quantity_pb2}`, the public measurement API
(`ledare.spec.measurements.{analysis,figure,measurement_type,roles_pb2}` and
`ledare.spec.measurements.*_pb2`), Ledare's library helpers (`library/gain.py`,
`library/comparator.py`), the type's own package when declared outside `ledare`
(or that package's direct generated `*_pb2` schema modules when declared under
`ledare`), and the checked helper modules themselves (refusing `ledare.sim.*`,
`ledare.schematic.*`, `ledare.pdk.*`, `ledare.spec.conditions`, `ledare.units`,
`ledare.parameters_pb2`, `ledare.spec.measurements.framework.*`,
`ledare.spec.measurements.harness`, `ledare.spec.measurements.protocol` and
`ledare.layout.*`), and requires that they call the framework's entry point,
`serve` of `ledare.spec.measurements.program`, only in their
`if __name__ == "__main__":`, and nothing else of it.** A custom type is Python
in a block's package that the runner runs as an action, so that reading a file,
the environment or unseeded randomness would make its results depend on where it
ran (concepts.md, "What block code may not do"); the entry point reads the
requests' file and writes the responses', which no type's code does. A helper
that reads the environment, in a library of a type's `deps`, or in a
dependency's `data`, through a filegroup or directly, fails the type's test
(ledare/spec/measurements/purity_sources_test.py). It refuses the measurement
API's reader of plots, `_plots`, as a name that no module may give a type,
imported from the package or from a module that imports it, as
`measurement_type` does, and as an attribute, of a module or of a value that
holds it, as a `Result` does, since it maps in place the files of the
directories that the program's entry point alone vouches for
(ledare/lint/purity_test.py). The check trusts external repositories, which are
third parties' code, and Ledare's framework, so that a block's code must be in
the main repository, as every block's is, for its types to be checked. It is a
detector of mistakes, as the blocks' purity tests are, not a sandbox: a
framework's helper that a type imports on purpose can still read the
environment. *Rejected:* each library in a type's `deps` held to a purity test
of its own (no shared library of the blocks', as `//blocks:process`, has one,
and a type's test would trust what it can't see); the type's module among its
block's `srcs`, which the block's purity test checks (Ledare's types are no
block's, and a block's code would carry its types'); the entry point allowed
anywhere (a type's code could serve calls, reading and writing files through
it).

**What a type sees of its fixture is a `FixtureView` (`protocol.proto`): the
testbench's own module's nets, its single ground net, its voltage sources with
their terminals and values, each value circuit.proto's `SourceValue`, the
fixture's element's own, as a drive's is (`Source.value`), and the probes bound
by the file's calls, already resolved by the runner; what crosses for the deck
compiler is the full `Fixture` (that testbench's package and, by module, what
its blocks carry beside their circuits: the places of their fingers, an
extracted block's units, its scale of the stress and its schematic's circuit).**
A fixture file's drawing and its values' expressions are the runner's, which
evaluates them at each condition into the testbench, as a bench's fixture
methods build it today, so that a type depends neither on the format nor on how
the runner builds a testbench, and a fixture that a program generates
(proposals/done/measurements.md, "The user's decisions", 1) is a testbench too.
Across all 26 types in Ledare and its blocks, types read only top-module nets,
ground, voltage sources and resolved probes (proposals/done/measurement_api.md,
step 3), so `Requests.views` carries that narrow `FixtureView` for the type's
program (freeing every type's closure from `Block`, `schematic`, `circuit`,
`pdk` and `simulator`), while `CompileInputs.fixtures` (written in a separate
`CompileInputs` file that no type's program receives) keeps the full `Fixture`
for the framework's deck compiler, decoder and verification view. What a type
needs of a fixture's values it reads through a role: AmplifierSwing sweeps about
its source's DC value, the common mode that the fixture gave it. A module's
annotations are those of every block of it, which `fixture_proto` refuses
otherwise, as a netlist has one subcircuit of a module, and a testbench through
the message compiles to the same request
(ledare/spec/measurements/protocol_test.py). An extracted block's schematic is
the one that the capture of the operating point keeps its nets by
(ledare/toolbox/ngspice/docs/decisions.md, "Every simulation keeps an operating
point ..."), which a block rebuilt from the message gets a copy of, and the deck
compiler compiles directly from `CompileInputs`, so that a call's view that
changes it changes neither the request nor what the deck compiler compiles.
*Rejected:* the full `Block` and `Pdk` passed to every type's program (until
measurement_api.md's step 3; pulled `schematic`, `circuit`, `pdk` and
`simulator` into every type's program); the fixture's drawing and values (each
type would evaluate expressions, the runner's work); the DUT apart from its
testbench (each type would build the testbench, which is the fixture's); a
fixture's value as a parameter as well, as the OTA's common mode (stated twice,
which nothing holds alike, as "A bench holds its fixtures, ..." rejects); a
fixture in each request (a population of an extracted DUT would repeat its
netlist a sample).

**A condition crosses as every field of `Condition` in `CompileInputs.calls`,
beside the PDK's descriptor in `CompileInputs.pdk`, for the deck compiler to
compile each simulation at it as today's planning does; a type's program reads
neither `CompileInputs`, `Condition` nor the PDK.** Its corners, its temperature
and its supply's scale as quantities, its supply's class, a Monte Carlo sample's
number and what varies, of a look's sample which devices draw mismatch
(`mismatch_mask`, which a check's samples leave unset, so that their requests
are as they were; "A look's population says which devices draw mismatch, ...",
below), its swept dimensions, a gradient, whose size is its parameter's field
(in V/m of the threshold, in 1/m of the current factor), and Ledare's estimates;
through its message a condition is the one given, to the last bit
(ledare/spec/measurements/protocol_test.py). A Monte Carlo sample's session is
the PDK's chunk of `monte_carlo_session` seeds that holds it, unless the
condition gives its own, `session_seeds`, which is for sign-off's own
measurements (the symmetry calibration's chunks of 32), as a simulation's
`device_currents` is; a spec's calls leave both unset, so that their decks are
the PDK's sessions' (proposals/done/measurement_api.md, "Sign-off's own
measurements"). The PDK's descriptor is in `CompileInputs`, once, as a pool is
of one PDK, so that neither a type's program nor the deck compiler carries any
PDK's descriptor files. *Rejected:* a report's `ledare.Condition` (its supply in
volts, not the scale that the simulator reads, and nothing of a sample's what
varies nor of a gradient); a PDK by its name, loaded from the program's runfiles
(every type's program would depend on every PDK, and a block's type on one added
later).

## The format of benches and specs

Benches and specs as data files (proposals/done/measurements.md, step 5), which
the crate `spec_format` in `ledare/spec/format` reads into its model and checks
([bench_format.md](../../bench_format.md)), and the runner, in
`ledare/spec/runner`, plans ("The runner", below); and looks, the format's third
kind of file, which the same crate reads, prints and checks
(proposals/done/looks.md, step 3; "A look is a third kind of file of the
format's, ...", below). For changes to the format, reader, checker or printer,
read the entries governing the part you change.

**A block's bench and spec are data, `<block>.bench` and `<spec>.spec`, which
the runner checks, and so are Ledare's fixtures', but for a unit test's spec
that the format can't state; a block names them in its verification,
`ledare_verification` ("A block's bench and spec are a target of their own,
..."), alone. The sign-off checks' own measurements and their pools are their
planners', no bench API for blocks: Rust programs, the electromigration, hot
carrier and symmetry checks', which read a spec of data's hooks through the
runner's crate `spec_fixtures` ("The checks read a spec of data's DC states and
activities through the runner's crate `spec_fixtures`, ...", below).** Two
implementations of one check drift unless something holds them together, which
only the ports needed (`spec_comparison`, deleted when the last block was
ported); the Python check cost two programs a spec check, 380, which every build
analysed, and its library entered every block's code; and fixtures written in
Python tested a path that no block takes. So the Python check, ledare/spec's
runner.py, is deleted with its programs and rules' branches,
`spec = "module:Class"` is refused, the sweep runs specs of data alone, and
Ledare's fixtures check the framework through the blocks' path: a spec that
measures nothing plans no simulation ("A spec of data that measures nothing,
...", below), a fixture's structural facts are held by its package's tests that
read the built circuit, not by its spec, and a fixture that falls short after
layout alone holds the coupling into a sensitive net to 0 (`layout().coupling`),
which only the schematic meets. Sign-off's test fixtures' specs are data too
(ledare/signoff/fixture_specs: the inverter's, the diode bias check's, a
differential pair's steered states, one of which steers, on purpose, a port that
no pair maps to another input, which the check refuses (pair_wrong.spec), and a
current mirror's), which the Rust planners read through `spec_fixtures` as they
read a block's. Whether the format can state a spec decides: a unit test keeps
its spec in its own code only where the format can't state it, as a hook that
raises to show that nothing calls it, or a class of the check's Python that is
no spec, and a Rust test gives hooks that no file states through `HooksSource`
(ledare/signoff/measure/hooks.rs) (proposals/done/measurement_api.md, Decided 5
and 8). *Rejected:* keeping the API for Ledare's fixtures (they would check the
framework through another path than the blocks'); keeping it for scripts that
measure beyond a spec ("A block's test or script that measures beyond its spec
...", below, serves them); keeping it for a measurement that the format can't
state (a block's own measurement type serves it, "A block's own measurement
types live in its `measurements/`, ..."); a format word for fixtures alone,
`layout().extracted` ("The format grows by additions, ..."); the sign-off
checks' own measurements as measurement types (an API that a block's types have
no use for: a measurement that gives its own fixtures, a condition for each
simulation, and device currents); those measurements moved onto the deck
compilation in Python before their port (Python written to be thrown away);
every sign-off fixture's spec as data whatever it costs (a spec that states what
the format can't, as a hook that raises, would bend the format for a test); none
(two ways to a testbench, and the Python specs kept for good).

**The model of a bench file and a spec file is format.proto's messages, package
`ledare.format`, proto3: a bench is its formulas, its fixtures and its
measurement instances, a spec its formulas, its DC states, its activities, the
reasons for the hooks that it lacks, and its tests; each kept in its file's
order, as a repeated message with its name, and each part that an error can
stand at with its place in the file.** A formula is its name and an expression,
or, of a spec, a product of conditions (`Conditions`), whose axes may name a
formula of conditions (an axis's `formula`), as a test's may; a fixture is its
ground, its placed elements, each a kind of `element.Kind`, its value and its
grid placement (`at`, `flip`, `turn`), its `wires` and `labels`, and its own
parameters, each a name and a dimension; an instance is a type by name, a
fixture with a value of each of its parameters, the type's parameters as
arguments, each an expression, a reference, a list of references, a string or a
flag, and a condition that it measures at instead of its test's
(`ConditionOverride`); a test is its axes of conditions, its measures, each an
instance of the bench alone or a population around it (`monte_carlo`,
`gradients`), and its expectations, each a value, a limit of one of five forms
and a label; and each entry, a fixture, an element, an instance, a DC state, an
activity, a test and an expectation, its `doc`, empty where it has none (below).
A model is a proto so that a GUI edits it as forms (the proposal's user's
decision of 2026-11-18); an element's order is its netlist's, so a map, which
keeps none, would lose it, and a reader of the model sees the file's order. A
place (`Place`: line, column, bytes) is unset where no file was read, as a GUI's
model, whose diagnostics then have none. What the OTA and its low-offset spec
need is modelled, with room for what the inventory adds: a fixture's parameters,
a condition override, an activity's transient and its steered inputs, the
passive corners; what the voltage divider's port added, an expectation's
guideline that its limit holds (`holds`, below); what the current mirror's
added, an axis of the block's own (`Sweep`, below); what the power switch's
added, a source's waveform in a transient (`Pulse`, below); and what the folded
cascode's added, an activity's most step, `max_step`, optional, as `Tran`'s
`max_step_s` is, which its slewing activity's transient states, as the Python
spec's did, and which the hooks give the checks' `Tran` where it is set. A
look's file is a third root of the same model, `Look` (proposals/done/looks.md,
step 3): its formulas, as a spec's, and its queries, each of one source
(`Query.source`), a test's or an activity's name or the measures that a pool of
the look's own plans, `Simulate`, each of them an instance of the bench, that
instance with some of its parameters replaced, `altered(...)` (`Altered`), or an
instance written whole, alone or as a population of Monte Carlo samples
(`Simulated`); and a query's `where` or `conditions` (`Conditions`), its test's
`measure`, its columns (`Column`, each an expression), its `window`,
`keep_bias_point`, `seeds` and `named` ("A query of a look states one source,
...", below). A pool of the look's own plans an altered instance and one written
whole as instances of a bench held in memory beside the bench's own, which the
model holds as a bench's (proposals/done/looks.md, step 9; "A look's query that
simulates saves each net inside the block ...", below). *Rejected:* maps by name
(no order); the compiler's types, as Stick's model is (the proposal's
"Rejected"); a field for everything of the inventory now (fixtures that a
program generates, stimuli from files, `worst`, `each` and functional checks, a
sweep's own dimensions), which each port adds when it needs it.

**An expression is held as its text, as its file writes it, with the place of
its first character, and parsed again when it is checked: Ruff's parser reads it
as if in parentheses, so that an expression over several lines of its file reads
alone as it does there, and `quantity_from_python` converts it, each node moved
to its place in the file.** The reader converts each expression as it reads it,
so that a model that a file was read into holds only expressions that convert,
and the checker converts it again, so that a GUI's text is refused as a file's
would be. *Rejected:* a tree of proto messages that mirrors the evaluator's
`Expr` (a GUI would print and parse it to edit it as the text field that the
user's decision makes it, and each node that the evaluator gains, as the port
adds what the specs compute, would change the model); the text and a tree
together (two that could disagree); the text without its place (an error
couldn't stand where its file has it); Ruff's plain expression mode (an
expression that its file breaks over lines, inside a call's parentheses, would
read only where it parenthesizes itself).

**A computed value is in the unit that its operators give, and an expression
that must be in another unit of its dimension states it, `to(expr, "m")`, the
quantity crate's node, which refuses a unit of another dimension; no unit is
normalized implicitly; and the checker types each file field (`r()`, `p()`,
`pdk()`) in its field's dimension, which states its kind — which the runner
types again in the unit that its file states, of that kind, but a figure of no
dimension in its field's declared unit — while typing each quantity figure of a
measure's result in the exact unit its result field states.** The expectation
core records a measurement in its limit's unit, so a limit's unit is its
report's: the low-offset OTA's limit on its offset per threshold gradient,
`0.1 * f * (condition().vdd / 2) / process().threshold_gradient`, is in
`V/(V/m)`, which its Python spec stated in `m`, by a factor of exactly 1, so the
spec writes `to(..., "m")`. A requirement read alone, `r().min_dc_gain`, is a
limit in the unit that its file states, `dB`, which the runner's check of the
expression keeps, as the checker reads no file's values; the field is of `dB`,
which takes `dB` alone ("Every Quantity field of every proto states its
dimension and its kind, ..."), so the checker types it in `dB` too, and no
file's unit decides what an expression of it computes; within a kind the two may
still differ by a unit's scale, `mV` of a field of `V`, which converts exactly,
but not where the field is of no dimension: `1`, `%`, `ppm` and, as like units
cancel since the proposal's step 5, a ratio's spellings, `V/V`, `mV/V` and
`A/A`, differ to the evaluator by more than a scale, as a number scales a slope
and a fraction cancels its denominator, so `q("10 mV/%") * r().fraction_pct` of
a field of `%` is 1 mV where its file states `0.1 %` and, read in the file's
unit, a slope of 0.01 mV/% where it states `0.001`, which a limit in mV refuses
(a slope in dB/% takes no arithmetic, by the decibels and ratios proposal's step
4); so such a figure reads in its field's declared unit (`scope::declared`), the
checker's, and every product and quotient of it, alone, in a formula or in a
table's case, computes what the checker typed; a measure's quantity figure is
always returned in its field's stated `(ledare.dimension)` unit (enforced by
`quantity.check_result` in `program.py` and at the runner's extraction boundary
in `figures.rs`), so the checker knows its runtime unit directly. `to` is a node
of the evaluator's tree rather than the format's, so that the runner evaluates
it as the checker types it. *Rejected:* units normalized to each dimension's
normative unit (a gain stated in dB would be recorded in V/V, a phase margin in
deg in rad); a unit field of an expectation (only a whole value or limit could
state one, in a syntax beside the expression's); the checker typing file fields
in a file's units (a variant's or a sweep's file may state another unit of the
field's kind and dimension, which the schema allows); a product's choice between
scaling a slope and cancelling its denominator made of each operand's typed unit
carried through the evaluator's tree (a formula's value and a table's case are
evaluated apart and cached, so every value of the runner's scope would carry its
typed unit too, where reading a figure of no dimension in its declared unit
gives each expression the checker's units at its leaves); every figure read in
its field's declared unit (a requirement stated in `mV` for a field of `V` would
be recorded in `V`).

**An expression of a Monte Carlo statistic is the estimate's arithmetic, as
spec.py's `Estimate` takes Python's numbers and quantities, and carries units as
a quantity's does, by the decibels and ratios proposal's step 8: a number scales
it, either side, and divides it, as times its reciprocal; a quantity multiplies
it, either side, and divides it, in the product or the quotient of their units,
and over a quantity of its own dimension it is their ratio, in `1`; a quantity
shifts it, either side, and a number shifts one of no dimension, as the quantity
that the number is in `1`; `to(x, "unit")` converts it as a quantity converts;
it negates and takes its absolute value; a spread is never negated; nothing else
of it means anything; and a geometric statistic takes its own list alone.** A
number is one written, a figure of a number's field or the condition's supply
scale, as a Python spec reads a float, and arithmetic of numbers alone; any
other value is a quantity, of the unit `1` too, or of a ratio of like units,
which is of `1`'s dimension since the proposal's step 5, and which its unit
can't tell from a number (spec_format's `estimates::number`, which the checker
and the runner share, so that both read an expression alike). What each step
gives of a statistic, its kind, its unit and whether it is a difference, and
what it refuses and in which words, is one definition that the checker and the
core both call ("A statistic's arithmetic is defined once, ..."): so its product
or quotient with a value in dB, a level, a temperature in `degC` or a compound
unit with a logarithmic part, a product or a quotient of a mean of temperatures
in `degC`, and `to(...)` into a unit of another dimension, are refused before
anything simulates in the words that the run refuses them in
(`arithmetic::step`). A mean in `degC` shifts by a difference in `K`, and less a
temperature it is a difference in `K`, which multiplies and divides as any
linear value, as their `sigma` in `K` does. So the sense resistor's spread,
`3 * sigma(drops.voltage) / r().sense_resistance`, is one current whether its
requirement says `0.01 ohm` or `10 mohm`, in `V/ohm` or `V/mohm`, which a limit
in `A` or `to(..., "A")` converts; before step 8 a statistic over a quantity was
an estimate of a number, its figure divided by the divisor's as written and its
unit cleared, which the spec stated by hand, so the second file gave a
thousandth of the first's current, and `to(3 * sigma(ratio) / target, "%")`
stated a spread of 0.02 as 0.02 %. Over a quantity of its own dimension the
divisor is converted into the statistic's unit and their ratio is in `1`, as
before step 8, so that a ratio's figures are the same to the bit, the current
mirror's spread over its target, the parallel capacitors' and the tiled array's
over their nominal bandwidths and the scheduling test's mean over its nominal
current, whose specs dropped the `to(...)` that stated their units by hand; over
another, its figures are divided by the divisor's as it stands, in the quotient
of their units as written, as `/` gives a quantity's, and a product is in the
product, the values multiplied as they stand (`linear_product`,
`linear_quotient`, which follow the evaluator's `1`). A number added to a
statistic of no dimension is converted into its unit, so that
`to(mean(gains.gain) / target, "%") - 1` is the mean's relative error, its ratio
less 100 %. `to(...)` converts a statistic into no unit in dB, a level or a
compound unit with a logarithmic part, though the quantity crate would convert
`W` to `dBm`: the checker's analysis of the estimate refuses one before anything
simulates, in the core's words (`bounds::converted_unit`), as a statistic's
arithmetic is linear, a spread in `dBm` would be the level of a difference, and
a bound below zero has no level; a limit in a level holds a statistic in its
linear unit as it stands, which the refusal names. A spread is never negated:
its negation, and a negative number or quantity that scales, multiplies or
divides it, are refused naming `abs(...)` (`bounds::never_negated`), as a spread
below zero passes any upper limit however large it is, as
`sigma(currents.id) / nominal.id` of a branch current of -1 mA would. The
checker refuses what the expression's tree shows, a negation of a spread,
through a derived value too, and a negative number or quantity written in place,
and the run what a figure's sign shows, so that
`3 * sigma(tails.current) / abs(nominal.current)` is the spread over its size. A
shift makes a statistic no spread, which then negates. A NaN never counts as a
pass, by the user's decision of 2026-12-11: a statistic whose estimate or a
bound isn't finite is refused, naming its figures (`estimates::not_finite`),
where each step of its arithmetic computes it, of one that was none or past the
doubles' range, its three figures checked before its bounds are ordered, as
Python's `min` and `max` would drop a NaN in the second; and where an
expectation takes it, alone, of `each(...)` or among `worst(...)`'s members, in
its own unit, before any is converted into its limit's or ranked
(`Expectation::new`), so that a statistic of finite samples whose sum overflows
is refused too. A limit judges one bound, which an infinite one passes on its
side, the check that samples spread skips a figure that isn't finite ("A
statistic of samples that don't spread is refused."), and a comparison with a
NaN decides by accident. A finite statistic held to a limit in a level is held,
as a mean of 0 W is to one in dBm, its bound of -inf dBm a comparison's alone. A
geometric statistic is an estimate of a kind of its own, a geometric mean or a
geometric spread (`arithmetic::Operand::GeometricMean`, `GeometricSpread`),
whose arithmetic is its own list, the one definition's: a geometric sigma's
power by a positive number, and nothing else ("A geometric statistic is the mean
or the standard deviation of its samples' logarithms, ..."); each step of the
arithmetic statistics', a product, a quotient, `to(...)` and a shift among them,
refuses one first, in the words that end with that list, and its power is
refused where it isn't finite, as the other steps are. The runner takes each
step as the expectation core's estimate does, which refuses what means nothing
of its unit, or would negate a spread, in its words, and refuses a division by a
number of zero as Python's `1 / divisor` raises, before the estimate scales; a
limit is a quantity, of no statistic. No arithmetic statistic is of samples in
dB, levels or compound units with a logarithmic part ("A statistic is of
quantities, ..."), so its arithmetic is a linear unit's or an absolute
temperature's. *Rejected:* a value of the unit `1` as a number
(`mean(fractions) + q("0.1 1")` would shift by a number, which Python's `plus`
of a quantity doesn't refuse); a statistic over a quantity an estimate of a
number, whose unit the spec states by hand with `to(...)`, as before step 8 (its
figure depends on the unit that its divisor is written in, and a unit stated by
hand converts nothing); a quotient over a quantity of its own dimension divided
as it stands, in the quotient of their units (its figures would round otherwise
than the ratio's of before, which every report that records one holds); a number
added as it stands to a statistic of no dimension (1 would take 1 % off a figure
in `%`, and a scale written `50 %` or `0.5` would decide what a number adds);
refusing a negated spread only at `at_most` (a range's upper bound, a member of
`worst(...)` and a shift would still take one), or recording that a spread was
negated (`Statistic.negated`, which only a limit that held resistors' size read,
and which the proposal's step 8 removed with the arithmetic that set it), which
gives up `at_least` of a spread negated on purpose, which no spec wrote; the
checker refusing a named figure's sign (only the run has it); a statistic that
isn't finite left to its limit, as a margin that isn't a number fails (an
infinite bound passes a limit on its side, and the check that samples spread
passes over it), or checked only of the new arithmetic's results, after its
bounds are ordered (a NaN bound dropped by the ordering, and one of the samples'
own statistic, would still pass); a bound that isn't a number kept through a
scale, a shift, a power and an absolute value, the other bound made none too, so
that it fails its limit, as step 7 had it before step 8 (two rules, of which a
refusal is the one that says why, at the step that made it).

**A statistic's arithmetic is defined once, in `bounds::arithmetic`, which the
checker and the expectation core both call: what a statistic of samples is and
the unit that it reads them in, which step each operator takes of a statistic,
what each step gives of its kind, its unit, whether it is a difference and where
its figures stand on its samples' axis, or refuses and in which words, in one
order, and which guideline a value of each kind holds; the core alone computes
the figures and holds what only a value shows, and the verification view reads
where a line's figures stand from the run's record of its statistic, never from
the expression's text.** A statistic's kind is an arithmetic estimate, a spread
or not, or a geometric mean or spread (`Operand`), a temperature an absolute one
by its unit's kind, a difference by its flag and its place on its samples' axis
by its own (`Typed`). `binary`, `unary` and `call` choose the step, as Python's
operators choose `Estimate`'s methods; `step` gives the statistic that it makes,
what its unit is made of (`UnitOf`: of kinds and dimensions alone, of the
statistic's own unit or of the statistic's and its operand's) and the unit that
it reads its operand's value in, or refuses; `signed` refuses what an operand's
value makes mean nothing, a negative factor or divisor of a spread, a divisor of
zero, a number's or a quantity's, as Python's `1 / 0.0` raises, and a geometric
sigma's power that isn't positive and finite; and `take` takes the two in the
one order of both, a number's divisor of zero first, as `1 / divisor` raises
before anything scales, then the kinds, then the value; a number's subtraction
is a step of its own (`MinusNumber`), whose negation the core applies as it
computes the figures. `samples_unit` chooses the unit that a statistic reads its
samples in, the normative unit that linear samples establish, which their
dimension fixes, or the first's of samples in dB or levels, and says what they
are (`Mode`: linear, in dB or levels), or refuses, where no sample's unit has a
normative unit or theirs disagree, in one wording (`Unitless`); and `of_samples`
says what a statistic of them is, a spread in its differences', a geometric
sigma a factor. `holds` says which guideline a value's kind can hold, of its own
unit, none a geometric spread, resistors' size an arithmetic spread alone and a
supply's wiring a value of a voltage's dimension, and a member of `each({...})`
is named by its key in its label (`bounds::keyed_label`), as the core records
it. The core's `Estimate` takes `take`, of every operand's value, and then
computes its estimate and bounds, its flags (`spread`, `geometric`,
`difference`) set from what the step gives, and refuses a divisor that converts
to zero past the doubles' range, which only the value converted shows;
statistics.rs reads its samples in `samples_unit`'s unit, as their mode says,
and makes each statistic's unit and flags of `of_samples`, holding at run time
what only the samples' values show: of a geometric statistic, each sample of the
first's kind and dimension and finite, and a linear one positive, as its
logarithm is taken, where an arithmetic statistic's samples, and finite negative
values in dB, are any; and the expectation core holds each value that it records
to `holds`, of its own unit, and then a drop of a supply's wiring, in V, to its
sign, which only its value shows. The checker's `spec_format::estimates::typed`
walks an expression that reads a statistic: a part that reads none the quantity
crate types, as the run evaluates it, and each step of a statistic the
definition takes, of the operand's kind and unit and of the value of a number or
a quantity written in place, whose refusal stands at the value, where the run's
stands at its node in the same words. It knows whether its unit is the run's
(`Found::exact`), as its `fixed` says of a quantity, of what the unit is made
of, so that a statistic over a requirement declared in `ohm` and stated in
`mohm` is in `V/ohm` to it, of `V/mohm`'s dimension and kind; the checker types
a statistic's samples in `samples_unit`'s unit, refusing what it refuses where
it knows that unit to be the run's and leaving it to the run else, and holds
each limit's guideline by `holds`, of each member's key and unit. So the checker
types no statistic as a quantity, and holds no flag of what an expression reads
that answers what the kind answers: the checker's `estimate` of a value, as
`Valued.sigma` before it, is gone, and so is its `number` beside a value's kind,
which said that a reduction of numbers was a number while its kind said a
quantity; where it reads each statistic (`statistic_places`) stays only to place
a refusal. The crate `bounds` is where the decibels and ratios proposal's steps
1, 4 and 8 put the rules that the checker, the runner and the core share, and
each depends on it already. A statistic's kind doesn't say where its figures
stand on the axis of its samples' figure, on which the verification view draws
its samples: `mean(x)` and `mean(x) - q("5 mV")` are both an estimate in the
samples' unit, but a limit of 3 mV of the second stands at 8 mV of x, and
`2 * sigma(x)` and `sigma(x) * q("2 V/A")` are both spreads, but the second is
no distance of x's. So each step says it too (`Axis`, `on_axis`): of samples, a
mean stands at its point, a standard deviation is a distance either side of
their mean and a geometric sigma a factor either side of their geometric mean
(`of_samples`); a spread stays a distance as a number scales or divides it,
nonnegative as `signed` refuses a negative, as a quantity of no dimension
multiplies or divides it, as it converts and as its absolute value,
`sigma(x) / 2` as `0.5 * sigma(x)`; a mean's absolute value stands either side
of 0, and a conversion leaves a mean where it stands; a geometric sigma's power
is a factor still; and anything else, a shift, a mean scaled or multiplied, a
spread multiplied or divided by a quantity of a dimension, or over one of its
own, a ratio, puts the figures at no point of the axis. The core carries it
(`Statistic.axis`), as it carries a spread's flag, and a measurement records it
of its statistic (`Sampled.axis`), which the view reads of the line's
measurements and of its groups' (the view's `statistic::recorded_axis`), so that
what it draws is what was run. spec.py's `Estimate`, which keeps no `geometric`,
keeps no axis, and one that it makes records none (`SAMPLE_AXIS_UNSPECIFIED`,
the enum's zero), which the core takes as off the axis and the view draws no
marks of, so that an absent field is never read as a record of one off it. The
view finds which statistic a row reads, through the plain derived values that it
reads alone or names, of a member of `each({...})` its entry's, once, for its
samples (`statistic::line_statistic`); the ratio that a margin in dB stands for
it reads of units alone, never of an expression ("A spec check's results are
shown by ..."). The runner's `arithmetic_tests.rs` holds the checker and the run
to one answer: every operation that the language writes of a statistic of each
kind, of linear samples, samples in dB and levels, against each form of operand,
a number, zero, a quantity of no dimension, of the statistic's dimension and of
another, a negative one, a field stated in another unit of its dimension than
its declared one, a level, a value in dB, a temperature and its difference and
another statistic, and `to(...)` into each kind of unit, which the checker types
(`check_derived`) and the run evaluates of samples (`Evaluation::derived`),
gives one statistic of one kind, difference, place on its samples' axis and
unit, the same spelling where the checker's is exact and the same dimension and
kind where it isn't, or one refusal's words, the same byte for byte but, of a
value that reads a field stated in another unit than its declared one, that
field's unit; each statistic's limit that holds a guideline, and each member of
`each({...})`, is held or refused alike, by its key; and a reduction over a
test's conditions of numbers is a number to both. The view's
`statistic_tests.rs` holds the view to the definition: each step that the
definition takes of a statistic of linear samples, of samples in dB and of
levels, read through a derived value, written in place and of a derived
statistic, is drawn where the checker's typing of it says that it stands, and
its margin in dB is written as a percentage of a level's ratio alone, of plain
dB in dB alone, whatever word made its samples. Where the two said different
things, the words are the clearer, each the core's but three: a product or a
quotient with a value in dB, a level or a temperature in `degC`, a shift by a
quantity of another dimension and a number added to a statistic of a dimension,
which the checker refused in the quantity crate's words for any value; `to(...)`
into a unit of another dimension, the crate's conversion's words, which the core
gave; a negative operand of a spread, as Python's `g` writes it; `to(...)` with
a text that is no unit, `to(...) states a value in a unit, and "x" is none`, the
evaluator's, which the reader says before either; a value that can't hold a
guideline, the checker's, which named the arithmetic that a spread takes as it
stands, where the core's named a scale alone; and samples of no normative unit,
the checker's and the runner's, which name the grammar's bounds where those pass
the normative spelling, where the core's said less. A spread's differences plus
a temperature, `sigma(t) + q("25 degC")`, which the checker typed as a
temperature, and a divisor of zero written in place, which it took, are refused
by both, as the run did, and the checker types a statistic in the unit that the
run gives, a mean of gains in `V/V` in `1` and a quotient by a quantity of its
own dimension in `1`. *Rejected:* two implementations, the checker's analysis
with the quantity crate typing a statistic as a quantity, and the core's own,
kept in step by tests (each of step 8's disagreements, a spread shifted that the
checker held as one, `q("1 K")` plus a mean in `degC` that it refused, a
statistic converted to a level that it took and a spread of temperatures that it
typed in `degC`, and a difference plus a temperature and a divisor of zero,
passed both sides' tests, which each wrote of its own answer); a test that holds
the two to one answer alone (it finds a disagreement where its cases reach, and
one definition leaves none to find); the definition in the core's crate,
`expectations` (the format's crate, and every program that checks a spec, would
link the core's statistics, its quantiles' table and its protos); the definition
of kinds alone, the checker typing a statistic's units by the quantity crate (a
unit, `V/mV` and `1`, and a refusal's words would still have two answers); the
figures in the shared crate (the checker has none, and the core's are Python's
to the bit); a unit's spelling held equal by the test whatever the checker knows
(a field stated in `mohm` where it is declared in `ohm` is the run's alone, and
the test couldn't tell an agreement from a conversion); each of the checker and
the core ordering a step's refusals itself (a number's divisor of zero came
first in the core, after the kinds in the checker); the view reading where a
statistic's figures stand from the expression's text, as its `sample_axis`
matched a bare `mean`, `abs(mean(x))`, `k * sigma(x)` and a chain of a geometric
sigma's powers, its `sample_axis_at` evaluated `k` for its sign, which the run
refuses already, and three loops of its own followed derived values (a second
definition, which drifted: `sigma(x) / 2`, `abs(sigma(x))`, `to(mean(x), "mV")`
and a spread over a quantity of no dimension stood off the axis, where the one
definition puts them on it); the view typing a line itself through the checker's
walk (it would show what the checker types, not what was run, and would need the
checker's schema, which it doesn't read); and the axis decided from a
statistic's kind and unit alone (a mean shifted is an estimate in the samples'
unit, and a spread times a quantity in V/A a spread, as above).

**A bench file is `<block>.bench` and a spec file `<spec>.spec`, beside the
block's schematic in its package, in a Starlark-like subset of Python's syntax
that Ruff's parser reads, with an optional file comment: a bench binds its
formulas, then its fixtures, each `follower = fixture(...)`, and then calls
`bench(measurements = {...})` once; a spec binds its formulas and then is one
call, `spec(...)`.** After the file comment come the bindings of formulas and of
a bench's fixtures after them (below, "A bench or a spec binds formulas at its
top, ..."), each name bound once: no name bound again, no other statement, no
computed name. A fixture draws its testbench on `.schi`'s grid: every element
takes `at = (x, y)` (with optional `flip` and `turn`), keyed by its name
(`dut()`, `vsource(dc, ac = ...)`, `isource(...)`, `resistor(...)`,
`capacitor(...)`, `inductor(...)`, `driver(dut(...))`,
`switch(on = ..., off = ..., threshold = ..., width = ...)`, `vcvs(...)` or
`vccs(...)`), and `wires` and `labels` connect its elements; an instance is a
call of its type's name, its fixture first, by its name, `follower`, or given
its parameters, `testbench(open_loop, common_mode = condition().vdd / 2)`, then
its parameters by keyword, and
`at = pvt(corner = ..., temperature = ..., supply = ...)`; a fixture's own
parameters are a list, each labelled with its name and stating its dimension,
`parameters = [common_mode := parameter("V")]`. A spec reads what its bench
names through `bench()`: a test's measures are a list, each labelled with its
name, of `bench().<instance>`, `monte_carlo(bench().<instance>, samples = n)` or
`gradients(bench().<instance>)`, and a hook's fixture `bench().<fixture>` or
`testbench(bench().<fixture>, ...)`; so a bench's fixtures and its measurements
are one namespace, which the checker holds a model to. An expectation is
`at_least`, `at_most`, `between` or `within` of its value and its limit's
operands, a band's with the keyword of its kind ("A band about a target states
its kind, ..."), and `label = "..."`, and where its limit holds a guideline of
the PDK's, `holds = "RESISTOR_SIZE"` (below); a test's conditions are a product
of `corners`, `passive_corners`, `temperatures` and `supplies`, as
conditions.py's, their values numbers in degC and fractions of the nominal
supply, and of `sweep`, an axis of the block's own, its values quantities
(below). A test is named without `test_`, which its reports add (the proposal's
"Specs: data"). A spec's DC states and activities are one namespace, as a Python
spec's methods are, of which ledare/spec/data_spec.py makes its class, so the
checker refuses a state and an activity of one name, at the activity, as the
class would keep one of them and leave the other out unsaid, and the class
refuses them too. A spec's expressions read a measure's result's field by its
name, `loop.phase_margin`, and a map's figure by its key,
`supply_current.currents["VDD"]`, which the format's converter makes a part of
the name's path; and a population's statistics, `sigma`, `mean`,
`threshold_sensitivity` and `current_factor_sensitivity` of a figure of its
measure or an expression of its figures (below), which the format's converter
makes a name of the evaluator's tree, as they aren't the evaluator's functions,
of a value; and every expression reads the framework's figures that no bench
measures, `layout().area`, `layout().width`, `process().threshold_gradient`,
`process().current_factor_gradient` and `condition().supply_scale` (`FRAMEWORK`
in check.rs), and a spec's the PDK's descriptor, `pdk()` (below). A file is at
most 256 KiB, as written and as the format writes it, nests at most 64 brackets,
and charges at most 256 tokens to an expression and the brackets around it
between their commas, across the lines that continue it, which its tokens show
before Ruff's parser builds a tree that would recurse deeply: every token is
charged but a leaf (a name, a number, a string, `True`, `False`, `None`), a
comma, a closing bracket, a newline or a comment, a keyword argument's `=`, a
dict entry's `:` and a label's `:=` in a list, so that no construct escapes by
not being named, as conditionals and chains of calls or subscripts did when
operators alone were. The OTA's files charge at most 12 and nest at most 7; at
the limits, the deepest that reading a spec reaches, of each construct and of
all mixed, is 544 KiB of stack, of starred arguments' nested calls, measured on
the tests' fastbuild, where a test's thread has 2 MiB. An expression alone, as a
GUI's, is held to the same of its own tokens, nesting at most 32 brackets, and,
as the format writes it, to the charge alone and at most 1000 bytes on one line
("There is one canonical text of a bench or a spec, ...", below). Both kinds of
file are formatted by the format's own formatter ("There is one canonical text
of a bench or a spec, ...", below). *Rejected:* one extension for both (a BUILD
file and a reader see the kind by the name); `.py` (a file that isn't Python's
would be linted, typed and imported as one); the fixtures as a dict of
`bench(...)`, `fixtures = {"follower": fixture(...)}`, as the format had until
the user's decision of 2026-11-19 (below); the fixture with its parameters as a
tuple or a keyword of the instance's (a word of the format's beside the type's
parameters), or as a call of its name, `open_loop(common_mode = ...)`, as the
format had (a name before `(`, where Stick's rule has a word); quantities in a
test's axes, `temperatures(q("-40 degC"), ...)` (conditions.py's API takes
numbers in these units, which reports record as quantities); a map's key as an
attribute, `currents.VDD` (a key needn't be a name, and a reader couldn't tell a
map from a message); a state and an activity of one name, each in its own dict
(a spec's class declares both as its methods, by their names); a fixture and a
measurement of one name (`bench().<name>` would name two things).

**The format's words, keywords and names follow Stick's rule, by the user's
decision of 2026-11-19 (stick_format.md, "Words, keywords and names"): a word
stands only before `(`, always with its brackets, never as a value by itself; a
keyword stands before `=` inside a call; any other bare name is one that the
file binds; and a quoted string is a fixed value or a name that its entry
declares, what it names of the circuit being a reference ("A bench and a spec
say what kind of thing each name is of, ...", below).** So the block's
parameters, its use's requirements and the condition are words whose fields an
expression reads, `p().bias_current`, `r().load`, `condition().vdd`, as a stick
diagram reads `p()`, and so are a spec's `bench().<name>`, `layout().area`,
`process().threshold_gradient` and the PDK's descriptor's `pdk().grid_nm`; the
constant is `pi()`; an instance's own condition is `pvt(...)`, and a fixture
given its parameters `testbench(...)`. A name that an expression reads bare is
written bare where it is bound: a file binds its formulas at its top,
`reference = condition().vdd / 2`, and a bench its fixtures,
`follower = fixture(...)`; a fixture's parameters and a test's measures are
labelled where they stand, in a list, as Stick labels a thing (stick_format.md,
"Labels and formulas' names"), by the user's decision of 2026-11-23:
`parameters = [common_mode := parameter("V")]` and
`measures = [loop := bench().loop]`. A label is read in its fixture or its test
alone, so two tests may each name a measure `curve`, as seven blocks' specs do,
the current mirror's `mirror` a `swept_input` in one test and a `highest_input`
in another; Python would read the same files alike, binding each name as its
test evaluates, its `measures` before its `expect`. A name bound at the top
means one thing in the file, so no fixture's parameter or test's measure is
named as a formula, which the checker refuses. A fixture's parameter labels
`parameter("V")`, a word's call, as Stick's labels stand before one:
`common_mode := "V"` would read as the name bound to a string. The reason is one
rule of words and names across Stick, benches and specs, and the procedural
schematics that are planned, so that a reader or a GUI reads each format as the
others, and one kind of name for one thing, written as it is read. A word can't
collide with an author's name: the reader tells them apart by the `(` that
follows a word, and an expression's path roots a word's fields at the word with
its brackets, `p()`, which no name can be, so that no word of the format's is
reserved, a measure may be named `layout`, `mean` or `max`, and a word that the
format adds later breaks no file. Python's own words, `if`, `in`, `class`,
`None`, are no names, as Stick's aren't, as written or as an identifier's
characters normalize (NFKC: `ｉｆ` reads as `if`), as the printer writes a name
bare, which must read as itself; soft keywords, `match`, `case`, `type`, are
names. The reader refuses them as a key, a binding, a label, a reference, a
keyword and an expression's name, and the checker in a model's. The fixtures
bound at a bench's top reverse the earlier rejection of top-level bindings
(scoping rules, and two names for one fixture): the top binds formulas and
fixtures, each once, which the file reads, a formula those above it, and a name
bound at the top means one thing in the file, so the top has no scoping, and
with no dict's key a fixture has one name. The model keeps its shape: a bench's
fixtures and measurements, each with its name, in the file's order, and a test's
measures and a fixture's parameters, each a name and what it labels. A form of
an earlier version is refused with what to write now: `parameters.x` with
`p().x`, `bench.offset` with `bench().offset`, a fixture's string with its name,
`pi` with `pi()`, and a dict of measures or of a fixture's parameters with its
first entry labelled, `{"curve": ...}` with `[curve := ...]`. *Rejected:* the
scopes and the format's own names as reserved names, `parameters.x`,
`condition.vdd`, `layout.area`, `pi`, as the format had (a word's name was
barred to authors, and each word added would bar one more and break the files
that had used it); names as strings, `"follower"`, as the format had (two kinds
of name for one thing, as a fixture was a string where an instance used it and a
dict's key where a bench defined it); a test's measures and a fixture's
parameters as a dict's keys, `measures = {"curve": bench().transfer_curve}`, as
the format had until 2026-11-23 (the same two kinds of name for one thing, a
string where it was bound and a bare name where it was read); a test as a
top-level `def`, its measures bound in its body, as Stick's subcells (a file
that reads as a Python script promises what the format refuses, a loop, a
condition, a helper, an argument); measures bound at the file's top (a test's
measurements would stand apart from it, and the names that tests share would
need renaming apart); `measures(curve = ...)` (a keyword, which Stick's rule
keeps for a word's); every measure named apart in the file, so that Python's
reading of a name bound once holds too (seven blocks' specs and a fixture of
Ledare's renamed, for what the rule of a test's scope already says); `p.x`
without brackets (a bare name would be a word's, not the file's).

**A bench or a spec binds formulas at its top, `name = <expression>`, as a stick
diagram does, by the user's decision of 2026-11-19: a name for a value, which
the file's expressions read by it, each use at its own condition as the
expression written in place would give it, evaluated once a condition and never
expanded, and one of a literal standing for the literal; or, of a spec, for a
product of conditions, which calls an axis or names a formula of conditions, and
which a test's conditions read as their axes; above a bench's fixtures, without
a `doc`, and each read somewhere.** The OTA's low-offset spec wrote its
reference, `condition().vdd / 2`, six times, and its gradients' budget twice,
and both specs `corners() * temperatures(-40, 27, 125)` in three tests each; a
formula names what they repeat once, `reference`, `gradient_budget` and `pvt`.
The rules are Stick's (stick_format.md, "Labels and formulas' names", "The file"
and "Names"), so that a reader reads each format as the other, and the same in a
bench and a spec: the top binds names, then comes one call. A formula reads the
words' fields, `p()`, `r()`, `condition()` and, of a spec, `process()` and
`pdk()`, literals, `q(...)`, `to(...)`, `pi()` and the formulas above it, never
itself or one below, a fixture, a fixture's parameter, a measure, a statistic,
anything of `bench()` or `layout()`: what a test reads of the layout decides
what a caller draws (`data_run.layout_reads`), which an expectation shows only
where it reads it in place. Each formula has one kind, a number, a quantity of
its unit or a product of conditions, which the checker infers, a value's from
its expression, typed in order, and conditions where it calls an axis or names a
formula of conditions above it, as the bindings that it reads make it, which the
reader tells by its words and those bindings, so that an alias of conditions,
`other = pvt`, or a product of them is conditions; each use is checked against
it: a value where an expression reads it, in its unit, and a number where it
scales a statistic, as a Python spec's float does; conditions where a test's
conditions read them; and one that reads `process()` or `pdk()` in an
expectation alone, as an activity's times and a fixture's parameters read what a
check of the layout simulates. Where the evaluator reads a literal otherwise
than a name, a formula gives what its expression in place gives, or is refused
where it is read, saying why: a formula bound to a literal, a number,
`q("40 degC")` or `pi()`, or to such a formula by its name alone, stands for the
literal at each use (`Formulas::in_place`), one node however many aliases lead
to it, so that `-temp` of `temp = q("40 degC")` is -40 degC as `-q("40 degC")`
is, where a negated name of degC or dBm means nothing, and a literal exponent is
read exactly; a formula of a computed value is refused in a dimensioned value's
exponent, which the evaluator reads exactly, as the fraction that its written
numbers make, and would refuse as no constant, while a dimensionless value's
exponent, evaluated written or named, reads any; and a formula of a constant,
`n = 41 / 2`, is held to an integer parameter's range when the file is checked,
as the constant in place is. A number, a quantity, an offset unit's sum or
difference and `to(...)` read their units alike written or named, which a test
holds formula against expression in place, of each case and of expressions made
at random, each with a part bound to a formula
(`//ledare/spec/runner:runner_test`, formulas_tests.rs). A formula is named as a
name is, bound once, beside a bench's fixtures too, and a bare name means one
thing in a file, so no fixture's parameter or test's measure is named as a
formula; a formula that nothing reads is refused, as Stick refuses one; a
bench's formulas are its own, as a spec's are, and neither reads the other's. A
product of conditions expands to at most `MOST_AXES`, 128 axes, as many as one
product could write within the operator budget, so that formulas that name each
other twice over can't make a test's axes exponentially many. A formula's
expression is held to the reader's guards as any expression, its length, its
nesting and its charge, after its `=` and in the parentheses that the printer
writes where it breaks it. One environment reads them, in one place: the crate
`spec_format`'s `Formulas`, each file's formulas converted or expanded once,
which the checker types and the runner's `Scope` evaluates at a condition
through `Values`, each formula once, when first read, of the framework's names
alone, so that the plan, the hooks (`_hooks`, data_spec.py), the sweep
(`_runner`) and the report read a formula alike, the bench's for its fixtures'
elements and its instances' parameters and the spec's for its hooks', its
conditions and its expectations; and a test's conditions are its formulas' axes,
expanded, before conditions.py's resolution. The OTA's files bind them, and
every request, report and table is the same bytes, no solver action rerunning.
*Rejected:* repeating the expression (one figure written six times, which an
edit must change in each); a formula with a `doc` (a binding has no keyword to
carry one, Stick's formulas carry no `why`, and what a formula means is said
where an entry reads it); formulas interleaved with fixtures (the top reads in
one order, formulas then fixtures, as Stick's formulas stand before its layout,
so a reader finds every formula above every fixture); textual expansion (a
formula copied into each expression that reads it, so that a chain of formulas
each reading the one above it twice costs exponentially many nodes, and a
refusal stands at a copy, not at the formula); a literal's formula read as a
name (`-temp` would be refused where `-q("40 degC")` reads); every formula in an
exponent refused (a dimensionless value's exponent is evaluated, written or
named alike); an alias of conditions read as a value (its kind would not be the
kind of what it names).

**An entry's note in a bench or spec is written as `doc = "..."`, by the user's
decision of 2026-11-19: optional, always the last keyword, one literal string,
never empty or blank, on a bench's `fixture(...)`, each element's word and each
measurement, and on a spec's `test(...)`, each expectation, `dc_state(...)` and
`activity(...)`.** A bench or spec keeps its file comment under the shared rule
(routing.md, "Stick diagrams, drawn schematics, benches and specs keep leading
`#` lines ..."). A `doc` is a field of each entry's message, which the checker
holds not blank in a proto edited by hand. A GUI shows and edits it beside its
entry, and the printer writes it. The keyword is `doc`: a bench's or a spec's
notes describe definitions, as docstrings do, with their reasons where they
matter, while Stick's `why` justifies a choice, and is required on the
statements that make an exception; Stick keeps `why`. The rule across formats: a
free-text keyword is literal, not blank, kept and shown, without meaning, and
its call's last keyword, and its word names its role: `why` justifies, `doc`
describes. A `doc` is prose, which the printer writes as a `"""` block where it
is long ("A long prose string is printed as a `"""` block, ...", below).
`testbench(...)` is no entry, so each of its keywords, `doc` too, is its
fixture's parameter; an instance's call takes `doc` and `at` as the format's
keywords beside its type's parameters, so a type's parameters have no field of
either name, which the schema refuses where it reads the types' descriptions,
and nothing shadows one. `no_dc_state`, `no_activity` and `no_steering` stay
what they are, the reasons that a spec gives for an absence, which it must.
*Rejected:* comments alongside entries outside the model (a GUI's round trip
would lose them); `why` (it justifies, and Stick requires it on an exception,
which a description isn't); a `doc` on any call (a `pvt(...)`, a
`testbench(...)` or an axis is no entry that a GUI shows apart); a `doc`
anywhere among a call's keywords (a printer would move it).

**There is one canonical text of a bench or a spec, which `print_bench` and
`print_spec` write, as Stick's `print` writes a diagram's; the formatter of
`//:format`, `spec_fmt`, reads a file's shape alone, as the reader does, and
prints it; and a block's format test holds each of its files to it, by the
user's decision of 2026-11-19.** A GUI edits the model and prints it back, so
the text is the model's: `print(read(t))` is `t` for every canonical text `t`,
and `read(print(m))` is `m` but for its places and its expressions' texts, whose
trees are equal, which the printer's tests hold on the format's fixtures,
Ledare's own files and models made at random from every field of the model, as
its descriptors list them (print_tests.rs). Its layout is Stick's (routing.md,
"There is one canonical text, which `print` writes; ..."): lines of 100
characters; a call, list or dict on one line where it fits, else broken after
its opening bracket, one element to a line with a trailing comma; `fixture`,
`bench`, `spec` and `test` always broken, and the dicts of elements,
measurements, DC states, activities and tests; keywords in their signature's
order, `doc` last; strings as JSON writes them, on one line, but prose that a
`"""` block writes exactly where it is long or holds paragraphs (below); a
file's formulas first, one to a line, and a blank line after them, as Stick's
printer writes them, then a bench's fixtures, each followed by a blank line,
then `bench(...)` (bench_format.md, "Formatting"). It differs from Stick's where
the model does. An expression, held as its text, prints from the tree that
Ruff's parser reads of it, with the parentheses alone that Python's precedences
need, so that its order of evaluation, and so its doubles, are kept, an integer
in decimal and a float as Python's `repr` writes it: a canonical expression's
text is its printed tree. A long one is broken before the operators of its
outermost operation, without the parentheses that Stick puts around a broken
formula, as an expression stands within a call's brackets; but a formula, at a
file's top, where no bracket continues it, stands in them where its operators
break it, as Stick's does, and a call that breaks after its own bracket needs
none. A dict or a list keeps the model's order, where Stick sorts a table's
keys: an element's order is its netlist's, which decides the requests' bytes,
and a test's, a measure's and an expectation's are the report's. An instance's
type's parameters stand in the model's order, as the formatter knows no type's
fields, and what says nothing is left out, an empty dict or list,
`typical = False`, a `testbench(...)` of no parameter, as Stick leaves out a
`None`, and an activity's one steered port is written alone, as a DC state's is,
and not as a list of one. Whatever reads prints as what reads: each guard of the
reader holds the canonical text too. The guards before parsing bound the parser
on the text as written: its length, the brackets that it nests and the tokens
charged to an expression and the brackets around it, which its tokens show, a
bracket inside a string none. Canonicalization nests no deeper, as it removes
the parentheses that a tree doesn't need and adds no bracket, but it can charge
more: a pair of parentheses that it leaves out closed its operators' charge as
written, `(+++++q("1 V"))` repeated. So the reader charges each expression's
canonical text too, alone and among the brackets that the printer writes around
it, an expectation's value among five, an activity's stop among three, and a
formula's after its binding's `=` and in the parentheses that break it, and the
canonical file whole, refusing at the expression what is past `MOST_OPERATORS`;
and its guards of length bound the canonical text, the model's: an expression's
1000 bytes on one line, which `1e15`, printed `1000000000000000.0`, grows
towards, and a file's 256 KiB, whose prose blocks indent each of their lines,
besides its 256 KiB as written. The checker holds a model to the same. The
reader refuses what the printer's layout can't write, at its place, so that
every expression that reads prints as its tree and none as written. And `format`
reads its canonical text back before giving it, and refuses it, as a fault of
the printer's, where it doesn't read or reads to another model, so that
`//:format` never writes a file that means another or nothing. The block's test
holds its files canonical, where Stick leaves that to `//:format.check`, because
a GUI's edit of a model must read back as the text that it printed, and a test
of the block's reads its files already. *Rejected:* the charge and the length of
an expression or a file as written alone (its parentheses and spacing would
decide, and a text that reads could print as one past them, `(+++++q("1 V"))` or
`1e15` repeated, which the printer's output must never be); guards that a text
and its canonical text meet exactly (no guard before parsing is the model's,
which parsing builds, and none of them may admit what Ruff's parser would
recurse on deeply); an expression printed as written (two texts of one tree
would both be canonical, and a GUI's would keep its spacing); printed from the
evaluator's tree (it drops a literal's form: `pi()` is its digits, `q("1e9 H")`
a value and a unit, and a statistic its call's text); dicts sorted, as Stick's
tables (the model's order means something); a test's `expect` always broken (a
test of one expectation, as the OTA's area test, reads on one line, as its
measures do, and each place in a spec below it would move); the check in the
runner's and `spec_data`'s rules (a file's layout would fail every action that
reads it, whose outputs don't depend on it); Ruff's formatter (PEP 8's
`typical=True`, which isn't the format's, and the specs alone, by linguist's
list, which tools/format/ruff_format.py leaves to `spec_fmt`).

**A long prose string is printed as a `"""` block, wrapped at its words to the
lines' width, but only where that is lossless, and otherwise stays one `"..."`
string however long, by the user's decision of 2026-11-19: the printer never
changes a string's value, and never refuses one.** Prose is a `doc`, wherever it
stands, and a reason, `no_dc_state`, `no_activity` and `no_steering`; nothing
else is, neither a name, a net, a label nor a unit. A block reads as its words
(`prose_blocks`, ledare/file_format/prose): each line's indent and trailing
blanks, a blank being a space or a tab, are dropped, and the blank lines before
and after its text; within a paragraph, line breaks and runs of blanks read as
one space; and a blank line, or several, parts paragraphs, which the model holds
apart by `"\n\n"`. Its text may start right after the opening quotes and end at
the closing ones, and `'''` reads as `"""`; any other character is a word's, a
space that isn't ASCII's too. A block holds no `\`, which the reader refuses at
it, saying to write the string as `"..."`; raw triple-quoted `r"""` is no prose;
and a triple-quoted string where no prose stands, a label, a key or a string of
an expression, is refused in words, so that no string reads as prose where it is
verbatim. The printer writes a block where the string is wrap-safe, reading back
from its block as itself (`wrap_safe`), and doesn't fit on its line,
`keyword = "...",` past 100 columns, or holds a paragraph break: `keyword = """`
at the keyword's indent; the text one level deeper, wrapped greedily at its
words so that each line with its indent is within 100 columns, a word longer
than that on a line of its own; a blank line between paragraphs; and `""",` at
the keyword's indent. A string with whitespace at either end, two spaces in a
row, a tab or any whitespace but a space, a line break but a paragraph's `\n\n`,
a `\` or `"""` isn't wrap-safe; nor is one with a space that isn't ASCII's,
which a block would keep but a reader would take for a space, or a control
character, which a block would hold unseen, so that what a block doesn't show
exactly a `"..."` string does. So `read(print(m))` is `m` and `print(read(t))`
is `t`, as before; the structure check refuses no prose string for its
whitespace, which stays on one line; and `format` still reads its output back to
the same model. The predicate is held to a literal read-back of the block
through the reader, of each kind, and the printer's models made at random hold
prose of every kind, short and long, both forms, and texts of untidy blocks as a
hand writes them, which format to the canonical (prose_tests.rs,
print_tests.rs). Of the reader's guards that the canonical text is held to, a
block changes only a file's length, measured on the canonical text, whose blocks
indent each line, which can take a file that reads as written past it, refused
where it is read; a block is one token of the lexer's, which nests and charges
nothing over its lines. Stick's `why` does too
([routing.md, Stick diagrams](routing.md#stick-diagrams)), so that the formats
agree. The reason is that a long doc read on one line, as the low-offset OTA's
gradient test's of 516 characters was, needs a reader's editor to scroll or wrap
it, and its review's diff marks the whole of it for a word changed, where a
block reads as a paragraph and a diff marks its lines. *Rejected:* every string
on one line, as the format had (the reason); adjacent string literals,
`("..." "...")`, as Python breaks a string (two literals of one value, whose
split means nothing and its spaces at either end of each part a reader's guess,
which the reader refuses as strings side by side, and a GUI's edit would split
again); normalizing any prose string's whitespace in the model, as a block reads
(lossy: a `"..."` string's exact whitespace, a file's or a GUI's, would change
as it is read, and the formatter would change a model); refusing a model's
string with stray whitespace (a GUI's edit would fail for a trailing space, and
a file's `"..."` string, which says each character exactly, would not format).

**A bench and a spec say what kind of thing each name is of, and a probe keeps
its kind to the simulation.** A fixture's nets, terminals and ports, a driver's
child, a steered port and each role of a measurement take references,
`net("out")`, `term("DUT/M1.g")`, `source("VDD")` (schematics.md, "What a
schematic names of its circuit is a reference that says its kind, ..."). The
reader holds each to its name's form, and the checker, which knows the type, to
its role's kinds (`Role::kinds`), so that a string or another kind is refused
with what to write before what it names is looked up. The model's `Reference`
carries the kind. The planner reads a `term` or a `port` where it is named and
saves a `net`, by the kind and never by the spelling, and refuses a `net` whose
path the schematic gives a terminal or an instance's port, since the reading
there is that one's, and a `term` of a block or a `port` of a device. A type's
program is given paths alone, as before, so the view that its Python builds
tells the two apart by the fixture's circuit
(`sim_compile_reading::connection_at`). `terminal = "p"` of `sources_for` and a
driver's `input = "a"` stay strings: each picks an end of what stands beside it.
*Rejected:* the kind told from a dot in the path (`M1.d` is a net's name too,
and a misspelt terminal was planned as a net to save); a role's own word at each
binding, `voltage_source("VDD")` (a second name for each kind).

**A role is a field of a type's parameters whose message the checker recognizes
by its full name, `ledare.Net`, a named net of the fixture (declared by a `wire`
or `label`), `ledare.Source`, a voltage source of the fixture, and
`ledare.Probe`, a net, a device's terminal or an instance's port inside the
fixture's block under test, by its path, `DUT/tail`, `DUT/M1.g` or `DUT/X1.out`,
a terminal's or a port's voltage read where it is named
(proposals/done/names_and_terminals.md, Decided 13), in `ROLES` (roles.rs), the
one place that says what each binds to; the measurement API defines the
messages, in `ledare/spec/measurements`, and a type's parameters import them.**
An instance binds a singular role by a reference and a repeated one by a list of
them, and every singular role is required. A type's description, which
`ledare_measurement` makes, names its roles too, each with its field, its
reference and whether it is repeated, and the schema refuses a description whose
roles aren't its parameters' role fields. The format's tests and the OTA's read
the types' descriptions, `<name>_description`, which
`MeasurementType::from_description` reads by the description's field numbers, as
no crate of protocol.proto is built, which imports the simulator's protos. A
result's map whose name is a repeated role's of the type's parameters is keyed
by what the instance binds it to, which the checker holds a spec's key to,
`supply_current.currents["VDD"]`, and one of a role of nets by its probes' nets'
names too, as a type gives them beside the nets', `voltages["tail"]`. The map is
the result's own field, of quantities, of exact lengths or of messages, whose
key the path reads first, `channels["out"].taps["min"]` held at `"out"`; a map
further in is no role's, whatever its name, nor a list of named messages, which
the same brackets read by an element's name, `groups["baseline"]`, and a
singular role keys nothing, as it binds one name, which a map of its name
needn't be keyed by (`walk_path`, schema.rs); a functional check's condition
read at a key, `is_true(channels["inp"].settled, ...)`, is held as a figure is
(`bound`, check.rs). *Rejected:* the references defined in the format (the types
own their schemas, which import them; the proposal's decision 5); a role
recognized by an option on the field (a second statement of what the message's
type says); the roles taken from the description alone (the field's message says
it too, and a description that disagreed would go unseen); the last map that a
path reads held to a role of its name (a map inside a message of the result,
`outputs["a"].taps["min"]`, was held to the instance's `taps`, and the result's
own map of messages to none, which the run then refused).

**A type's repeated quantity or number parameter is a list of expressions,
`samples = [r().max_settling_time]`, each typed in the field's dimension, as a
repeated role is a list of references, `currents = [source("VDD")]`, and a
type's singular quantity one expression; a repeated quantity or number is also a
list of the block's figures read whole, `plates = r().plates`,
`codes = r().codes`.** The current DAC's CodeTransition reads its error at the
times that its parameters list, one in its spec and three in its
characterization (blocks/current_dac/characterize.py), and the mirror bank's
step reads its settling in two bands. A list of references is a role's, a list
of other expressions a repeated quantity's, and a list of both is refused, as a
list's elements are of one kind; an empty list reads as a role's of none, which
a repeated quantity takes as none. The model holds it as an argument's
`Expressions` (format.proto), which the printer writes as a list; the structure
refuses one of no expressions, which would print as `[]` and read back as
`References` of no names, the empty list's one form, so that a model reads back
as itself. A repeated number, a `double`, `float` or integer field, is a list of
expressions too, `codes = [0, 2047]`, each of dimension `1`, and an integer's
whole and in its type's range, which the checker holds a constant to and the
runner every element where it binds it, as a singular integer's, and `[]` is
none of them, as of a repeated quantity: the DAC driver's conversions of an ADC
built on Ledare take the codes that they find as `repeated int32`. The runner
refuses a number that it binds, singular or an element, at its expression's
place in the bench where the model has one, as it does an evaluation's error, so
that a refusal tells a list's elements apart. *Rejected:* a parameter for each
time (a type's parameters would be its uses' counts); a list of quantities
written in one string (an expression is a value of its own, which reads the
requirements, `r().max_settling_time`); a repeated integer written as a repeated
quantity of `1`, which the type rounds (the type, not the checker, would refuse
a fraction, at run, without the file's place); a type's description refused for
a parameter that a bench can't set (Python callers set every kind, and a bench
leaves the field at its default); lists of bools and strings, which no type has
asked for.

A list of the block's read whole is a path of `p()` or `r()` alone, written as
the argument's one expression, which ends at a list of quantities, exact lengths
or numbers of the parameters or requirements, through their messages' fields,
their maps' and named lists' elements by their keys and their lists' by their
positions, `r().windows["fast"].times`; the type takes every element in its
order, each as `r().plates[0]` reads it, an exact length in nm and a number in
`1`, which a repeated number's binding holds as it holds a list of expressions'
elements, an integer's whole and in its range and a float's finite once rounded
to one, as a singular number's and a list of expressions' are, `1e40`
overflowing a float, refusing one by its position; the DAC driver's conversions
take their codes as `repeated int32`, which a block's requirements may hold too.
The ADC's DAC driver gives its thirteen plates' figures to seven calls, each a
list of the requirements' plates, which it wrote element by element,
`[r().plates[0], ..., r().plates[12]]`, thirteen positions written at each call
that nothing held to the list's length. The model has no form of its own for it:
the reader can't tell `r().plates` from `r().load` without the schema, and an
argument's `Expression` given to a repeated quantity or number is one nowhere
else, so the checker, which knows the field, reads it as the list (`read_list`,
`Across::Whole`), and the runner (`evaluated_list`) and the bench's view alike;
a singular quantity's expression reads one element, as every other expression
does ("Every expression reads an element of a list of quantities, exact lengths
or numbers, or of a map of quantities or exact lengths, ..."). The checker types
the list's elements in the field's dimension, of length where they are exact
lengths, and refuses a figure (a list of one is `[r().load]`, which it suggests
where the figure is of the list's dimension, so that a one-element list is
written as one and nothing turns a figure into a list), a map (which has no
order of its own that a type's positions would read), a range of a list, any
other expression, arithmetic of a list among them (an expression is of figures),
and a path of another word's, `condition()` or a formula, which hold no lists;
the runner refuses the forms that the checker does, as a model it hasn't checked
may hold one, by the list's field, so an empty one too, and holds each element
in a unit and finite, as it holds `r().plates[0]`, refusing it by its position,
but leaves its dimension to the checker, as it leaves every quantity argument's,
a singular one's and a list of expressions' (a planner called without the check
packs the quantities that it is given, as the CLI never does; a number's, which
it binds in `1`, it refuses there); and a list that the file leaves empty is
none, as `[]` is; the bench's view reads each element by its path's parts, never
by its text written again, which a key's escapes would change, and holds the
list as the planner does, showing the planner's reason where it refuses an
element. The checker reads no file, so the list's length is the type's to hold,
at run, as it holds a list of expressions'. *Rejected:* a spread,
`[*r().plates]`, a form of the reader, the model and the printer of its own,
whose use is to join lists with figures, `[r().first, *r().plates]`, which no
type has asked for (it is a feature of its own, beside a list read whole); a
list's arithmetic, element by element, `r().plates * 1.1` (an expression's value
is one figure, and a list's would be typed and printed apart); the list of a
formula (a formula is a figure, a table's or a dict's, read where an expression
reads it).

**Every expression reads an element of a list of quantities, exact lengths or
numbers, or of a map of quantities or exact lengths, of the block's parameters
or requirements, `r().plates[0]`, `r().plates[-1]`, `r().codes[0]`,
`p().levels["low"]`, wherever it reads `p()` and `r()`, a bench's values, a
formula and a hook's as a spec's expectation does; one element alone, as the
list or the map whole, or a range of a list, is refused in every expression, an
expectation's value of several too, which reads across a measure's collections
and the layout's coupling alone, but a type's repeated quantity or number
parameter's, which takes a list whole ("A type's repeated quantity or number
parameter is a list of expressions, ...").** The ADC's DAC driver drives an
array of thirteen plates, each with its own capacitance, bottom-plate parasitic
and series resistance, which its bench's fixtures wire plate by plate and its
children's requirements read from one list each: held as requirements, the
parent's bench reads each plate's figure from them, where it had restated the
thirteen literals in two fixtures and seven calls, which nothing held to the
children's. The checker typed such a path of quantities (`read_path`), though
not yet one of exact lengths, the runner walked both (`walk`), and the checker's
own word for a list read whole was to read `p().steps[0]`, but the expression's
reader refused it outside a spec's expectation as a subscript: it took a key
there of `pdk()`, an axis and `schematic()` alone (`holds_own`). A list's
position is an integer written, from the end where it is negative, as an
expectation's is; the checker reads no file's values, so it can't hold a
position to the list's length, and the run refuses a position that the file's
list lacks, and a key that its map lacks, as it refuses a measure's
(`//ledare/spec/runner:runner_test`). An element of exact lengths reads as a
singular one does ("An exact length, a field of `ledare.Length`, reads as a
quantity of length in nm, ..."), in the checker and the runner alike, and its
fields are refused. An element of numbers reads as a singular number does, in
`1`, and of the PDK's descriptor's integers named `*_nm` as a length in nm (a
double so named is a number, as a singular one is); the checker read no element
of a list of numbers, though the runner walked one, which a block's requirements
of codes, as the DAC driver's conversions take theirs (`repeated int32`), would
hold. A 64-bit integer is read within ±(2^53 - 1) alone, as an expression's
value is a double, which beyond it reads two neighbours as one and their
difference as none, and the runner refuses one beyond where it reads it, set or
at its declared default. An element of a list of numbers is read of the block's
parameters and requirements, and of the PDK's descriptor where an expression
reads `pdk()`, a spec's; a list of them whole, as a type's repeated parameter's
value, of the parameters and requirements alone, as every list read whole is; a
measure's result's numbers are of no unit that an expression knows, as a step's
samples in V are, which its type reads, and none of them is read; an
expectation's value of several reads no list of numbers across, `each(...)`,
which no spec has asked for; and no expression reads an element of a map of
numbers, which no type or block has. Since a key is any string, the values and
units that an expression's evaluation reads are keyed by their paths' parts, not
by their parts joined with dots, which two paths whose keys hold `].` and `.[`
would join alike, `r().groups["a"].levels["b].levels.[c"]` and
`r().groups["a].levels.[b"].levels["c"]`, each reading the other's value (the
quantity crate's `Units` and `Values` of a map by `Vec<String>`; the checker,
the formulas, the runner and the results view). A measure's map's key stays an
expectation's, and a bench has no measure. *Rejected:* a field for each plate's
figure (a block's requirements would be its uses' counts, as a type's parameters
would be, "A type's repeated quantity or number parameter is a list of
expressions, ..."); the figures written in the bench (two places, the parent's
copy and the list that its children read, which nothing holds alike); a computed
position, `r().plates[k]` of a formula `k` (an index is a table's key, read of
an axis alone, "A table of cases chosen by an axis of the block's own is a
formula, ...", and a written position is what each element's use states).

**The checker checks a bench and a spec that reads it against the descriptors of
the block's parameters and requirements and of `ledare.Condition`, against each
type's description, as `ledare_measurement` makes it (`MeasurementType`: its
name, its parameters' and result's full names, a FileDescriptorSet of them and
their imports, its roles, and whether it is a search and of how many stages),
whose sets join the block's in one pool, read from the description's bytes
(`MeasurementType::from_description`), and against the ports of the block under
test: every expression's dimensions, each name resolved first; every fixture's
connectivity resolved with its elements' connections and the block's ports,
every one on a net; every element's value, every argument and every fixture's
parameter of its dimension; every role bound to a net or an element of its kind
that the fixture has, and every required parameter given; every name that a spec
reads one that its bench or the framework has, a population read through a
statistic of its kind; every expectation's value and limit of one dimension, a
band of a kind that its target takes, a tolerance of its value's differences and
a relative one a number, and, where it knows a limit's units as the run gives
them, a range's bounds of one kind that convert into each other and a band's
tolerance in a unit that the band takes about its target, as the expectation
core holds them, by the same rules (ledare/spec/bounds.rs, "A band about a
target states its kind, ..."); every label that it knows typed in one unit by
its first typing ("A label is recorded in one unit, ..."); and refuses any
statistic whose samples' exact unit has no normative unit (such as `dB`,
`dB/Hz`, `dB/Hz^(1/2)`, or `g^34`); and every hook answered either way, one DC
state typical.** A name resolves to a requirement's or a parameter's field's
dimension, a number's `1`, a fixture's parameter's dimension, a measure's
result's field's exact unit (since both `program.py`'s `_checked` and the
runner's extraction boundary in `figures.rs` hold every result's quantity to its
field's stated `(ledare.dimension)`), and a statistic's figure's, a
sensitivity's over its gradient's, and `pi()` is the constant, a number; so a
limit's unit is known statically (`fixed: true`, propagated by
`expression_exact` strictly when every leaf outside `to(..., "<unit>")` is exact
— never extrapolating from a representative unit of an unfixed operand) from
literals, constants, numbers (including numeric fields,
`condition().supply_scale`, and `schematic().mosfets[...].multiplier`), the
condition's own figures (which the runner gives in their fields' dimensions,
`vdd` in `V`), tables whose cases are all fixed in one unit, and a measure's
result's quantity figures (never an exact length `ledare.Length` or PDK `*_nm`,
which stay typed in `m` and unfixed, nor `layout()` figures, which are
file-backed in `BlockUnderTest`, nor a statistic), or where `to(..., "<unit>")`
fixes it, itself or through a formula, which keeps the exactness that its
expression has in place. Typing exact lengths in `nm` statically was tried and
removed because changing lengths' static spelling ripples into table-choice
combinations, unit grammar-length bounds (including sensitivity quotients), and
fallback diagnostics on unfixed expressions. The runner reads exact lengths in
`nm`. When preparing an expectation for recording, `between` converts its upper
bound into its lower bound's unit within its kind, and `within` takes a band of
a kind that its target takes and a tolerance that the band takes about it. Where
an expression or limit bound reads any non-exact operand outside `to(...)`, the
checker makes no new refusal of a tolerance's unit and runs only its dimension
checks, but holds a band to its target's kind where it types the target as a
level, in `degC` or in a compound unit with a logarithmic part; the checker
first types a swept axis in its first stated unit, then checks the other swept
units in combination. Thus `within(gain, q("0 V/V"), absolute = q("0.05 dB"))`,
`within(m.gain, m.gain, absolute = q("10 dB"))`,
`between(m.gain, m.gain, q("100 dB"))`,
`within(response.dc_gain, to(r().min_gain, "dB") + q("0 dB"), factor = q("1 V/V"))`,
`within(q("0 dBm"), q("0 dBm"), factor = q("1 mW"))`, and
`within(q("1 dBV"), q("2 dBV"), factor = q("1 dBV"))` are all refused at check
time in the run's words (while a factor in dB about a level target is accepted,
and a linear tolerance about a linear target in any unit of its kind, even for a
level value), whereas a limit reading a file's quantity field (`r()`, `p()`,
`pdk()`), an exact length, a `layout()` figure, a `process()` gradient, a swept
axis, a multi-unit or unfixed table, or a statistic is held to its dimension
(ledare/spec/bounds.rs). Every arithmetic `.spec` statistic (`sigma`, `mean`,
`threshold_sensitivity`, `current_factor_sensitivity`) refuses samples in dB, of
levels or of a compound unit with a logarithmic part, by the kind that the
checker types them in, whatever their unit's exactness, and the run and the core
alike, in one wording (`bounds::statistic_unit`; "A statistic is of quantities,
..."), in a statistic's own name (`threshold_sensitivity`, not the core's
`gradient_sensitivities`), naming what to write: the statistic of their values
in their linear unit, `mean(to(x, "W"))` of levels in dBm, or of their ratios,
`mean(amplitude_ratio(x))` or `mean(power_ratio(x))` of values in dB, and
`geometric_mean(x)` and `geometric_sigma(x)`, which take them and refuse a
temperature in degC and a compound unit with a logarithmic part ("A geometric
statistic is the mean or the standard deviation of its samples' logarithms,
..."); a sensitivity of either would be in a compound unit with a logarithmic
part, which no arithmetic makes. Of what remains, the unit that a statistic
reads its samples in, and what they are, linear, in dB or levels, is the one
definition's (`bounds::arithmetic::samples_unit`), whose refusal, of samples
whose exact unit has no normative unit, as a unit whose normative spelling
exceeds the unit grammar's bounds (`g^34`), the checker says at check time where
it knows the samples' unit to be the run's, and of samples that establish no
normative unit, as `V` beside `A`, the core at run time, in one wording
(`Unitless`), which states the bound without suggesting a respelling; the core's
statistics, which Python's `sigma` and `mean` call too, take no unit to compute
in, as no statistic is of another than its samples' normative unit; each error
says what exists instead, and a name of an earlier version of the format,
`parameters.x`, what to write now. An integer argument is a number, and a
constant one, which the checker evaluates, is whole and within its field's width
and signedness (`Integer`), and within 2^53 - 1 either way, beyond which a
double may be another integer than the one written; the runner holds every value
that it binds to the same (`Integer::refusal`). A repeated role left out binds
nothing, as `[]` does, so that a spec's key of its map is refused. Before any of
it, the checker holds the model to the reader's rules of structure
(structure.rs, in the reader's words, names.rs): each name of its kind and once
among its siblings, a bench's fixtures and measurements of one namespace, a
file's formulas bound once, beside a bench's fixtures, and none named as a
fixture's parameter or a test's measure, each doc none or not blank, each
keyword once, of a type's parameters and of every use of a fixture, an
instance's, a DC state's and an activity's, through one path, each oneof set,
each count and reason one that a file could write, and each temperature and
supply of a condition, an axis's or an override's, finite; a GUI edits the proto
without a file, so the checker trusts no reader, and of a name given twice it
reads the first. It doesn't check yet what needs the runner or the types'
programs: that a type's analyses suit its fixture, a statistic's arithmetic by
kind (step 3's fifth slice), a whole number's value where it isn't constant, a
map's key where no role keys it, a label given twice, or whether the block has a
differential pair, which its schematic says. *Rejected:* the checks in the
runner alone (an error would show after planning, one at a time); the types'
schemas compiled into the checker (the types are programs of any package, which
a bench's `deps` name); a limit's exact unit of the dimension that a file field
is typed in (a tolerance of `q("10 mV")` about a requirement that its file
states in mV would be refused, which the run takes); the checker refusing every
bound whose unit it can't know and requiring `to(..., "unit")` in specs (it
refuses working specs — `blocks/fd_ota/fd_ota.spec`,
`blocks/mirror_bank/mirror_bank.spec`, and the many limits that read `r()` —
whose units already agree); a tolerance or a bound converted across kinds (a
tolerance in dB about a target in V/V has no conversion as an amount — 0 dB
would be 1 V/V — so a tolerance and a range's bounds convert within their kind
alone, "A band about a target states its kind, ..."); a limit's dimension alone,
as the checker held it before (`within(gain, q("0 V/V"), q("0.05 dB"))` passed
it and failed the run); the checker's typing of a unit that isn't exact applied
to its tolerance's kind (an expression's arithmetic of an axis that the spec
writes in two units can give another kind at each: times `q("10 dB/%")`, an axis
written `q("0.1 %")` and `q("0.001 1")` is in dB at the one and in dB/% at the
other, which the checker types at each written unit and planning holds as the
run gives it, until step 4 of proposals/done/decibels_and_ratios.md refuses
arithmetic on a slope).

**When a target's checks are planned (`spec_runner::plan::plan`),
`ledare/spec/runner/limit_units.rs` checks every `between` and `within`
expectation (including values wrapped in `each`, `worst`, `sum`, `greatest`,
`least`, `peak_to_peak` or `greatest_to_least_ratio`) whose required operands
have exact scalar units fixed by the target's files, its planned sweeps,
non-population measures' declared fields, plain value formulas of those and
plain scalar `derived` values of those, calling the shared bound predicates of
`ledare/spec/bounds.rs` through `ledare/spec/recording.rs`
(`check_between_units`, `check_band_units`), and refuses a resolved bound-unit
mismatch before anything simulates (even if a run might fail that condition at
extraction or fail that expectation's value before recording its limit); every
unit check that neither the static checker nor planning makes is deferred to
recording after simulating, where it runs if that expectation evaluates its
limit.** The check runs once in `plan::plan` before any request is built
(including in-process callers such as `data_run.calls` through
`runner_extension.rs`), over the tests and resolved conditions that planning
selects (`checked(spec, unsimulated, defers_layout)?.run`,
`spec_formulas.expanded`, `resolve(&expanded, pdk)`), deduplicating each test's
conditions by the unit tuple of only the swept axes read by that test's
3-predicate limits so large sweeps pay once per distinct relevant axis-unit
tuple. When any limit is refused, `plan::plan` returns the limit refusals alone
before per-measure planning. An operand is eligible iff it is not a crossing
bound (`!each`), converts with `spec_format::tree(bound, true)` with no
statistics and every literal formula (including aliases of earlier literal
formulas) substituted in place (matching `Formulas::in_place`; inside a formula
definition itself, only earlier literal formulas bound above it are substituted,
matching `Formulas::new`), every name resolves to an exact unit — a
non-population measure's non-crossed figure is typed from its declared unit via
`spec_format::read_path(..., Across::Never)` where that unit is not `"any"`
(with `reading.length` resolved to `"nm"`, matching `scope::length_of`,
independent of how the static checker types exact lengths), a plain value
formula (`formula::Value::Expression` / `Held::Value`) resolved iteratively in
written order (`0..spec.formulas.len()`, with no recursion across formulas,
sparse caching of reached axis-independent formulas across the spec, and one
reused sparse working map cleared per distinct axis signature for reached
axis-dependent formulas so memory stays linear in the formulas read rather than
`formulas × signatures`; `Held::Table`, `Held::Keyed`, `Held::Conditions`,
`Held::Unset` and anything that reaches one are treated as `Unknown`), a plain
scalar `derived` value of the test resolved iteratively in written order
(`0..test.derived.len()`, with no recursion across derived values and shadowing
only earlier derived entries; collection reductions and statistics in `derived`
are treated as `Unknown`, and provenance flows through to any refusal), or a
framework name (`p()`, `r()`, `pdk()`, `condition()`, `condition()["<axis>"]`,
`layout()`, `process()`, `schematic()`) read through `Scope::named` on the same
`Messages` and `BlockUnderTest` the run reads (unset or unreadable file fields
are `Unknown`, never an error; `layout()` figures carry provenance since a
`BlockUnderTest` can state them in units such as `um`) — and
`quantity::evaluator::check(&tree, &units)` succeeds (a `check` error is
`Unknown`). Eligibility applies only to the operands each rule needs: `between`
requires both bounds known, and `within` its target, which decides which bands
apply, and checks its tolerance's unit too where that is known (so a band with
an eligible scalar target and a crossing tolerance is still decided at plan);
everything else is `Unknown` and deferred to recording if reached. Refusals
report in spec order (test order, then expectation order, then first refusing
condition order) with the spec's location (`expectation.place`), the shared
predicate's exact message (naming the written label template under `each(...)`
rather than expanding `{}`), and a parenthesized provenance note (such as
`(r().min_dc_gain is in dB)`) for non-fixed sources, deduplicated across
conditions. Nothing else is checked at plan time: no `at_least`/`at_most`, no
label inventory, no one-unit-per-label pass, no collision detection, and no
imitation of table/keyed selection, staging, aggregation or naming, so by
construction — and verified by `plan_accepts_every_cleanly_recorded_run` in
`ledare/spec/runner/report_tests.rs` — whenever the run records cleanly,
planning accepts. *Rejected:* the re-typing pass of PR #305 (imitated the run's
selection, staging, aggregation and naming; ten disagreements in two reviews);
running `evaluation.rs` on fabricated results (results are not representative of
extractions, value-dependent errors are not separable from unit refusals, and
placeholder values can decide a unit outcome); leaving all of it to the run (34
of 34 statically undecided `between` and `within` limits in the repository were
decidable at plan time by this narrow check).

**An expectation states the guideline of the PDK's that its limit holds as
`holds = "<name>"`, after its `label`, the name of a value of `ledare.Holds`
(ledare/spec/holds.proto) but its unset one, as a fixed value is a string, as
Python's `expect(..., holds=RESISTOR_SIZE)` stated it; the model keeps it as a
`Reference`, its name and its place.** The voltage divider's spread holds
`RESISTOR_SIZE`, which the sign-off table rates by it (signoff.md, "A guideline
of the PDK's that only a limit of the block's spec can hold ..."). The checker
refuses a name that the enum, which the condition's descriptors import, doesn't
have, listing those it has; `RESISTOR_SIZE` on a value whose final operand is no
arithmetic spread (`arithmetic::Operand::Spread`), `sigma(...)` scaled,
multiplied, divided, converted or its absolute value, through a derived value
and in `each(...)` too, so that a spread shifted, as `sigma(x) - 0.01`, is
refused before the run as the core refuses it, its `Statistic.spread` cleared by
the shift, which the one definition of a statistic's arithmetic says to both ("A
statistic's arithmetic is defined once, ..."); and `SUPPLY_WIRING` on one of
another dimension than V; the runner gives the expectation core the value, which
holds it as Python's `expect` did, refusing in its words what else it can't
hold. *Rejected:* a word, `holds = resistor_size()` (a word reads a figure,
where this names a fixed value); the enum's number (no reader knows it); a
lower-case name (the descriptors, the sign-off file and every doc name it
`RESISTOR_SIZE`).

**A spec reads the descriptor of the PDK that its check is on through the word
`pdk()`, in its expectations and its formulas alone, as `process()`: its fields
by name, a repeated message whose messages are named, as its classes, by an
element's name, `pdk().resistor_classes["poly_high"]`, a quantity in its
dimension, an integer named `*_nm` a length in nm, as the descriptor states its
lengths, and any other integer a number; and the block's descriptors hold
`ledare.Pdk` (`//ledare/pdk:pdk_proto`).** The voltage divider's resistance is
held to an estimate from its resistor class's sheet and end resistances and its
units' width, which its Python spec read from `self.pdk`. A block's check is of
one PDK, so a descriptor's figure is the check's constant; the runner reads it
from the block under test that `ledare/spec/dut` writes, which holds the
descriptor, decoded by the block's descriptors, which the checker holds to
having its message, naming the target to add. A repeated message is read by its
elements' string field `name`, as pdk.py's `resistor_class(name)` finds a class,
a key of the path as a map's is; a key that names no element is refused where it
is read, as a Python reader raises. Every field of pdk.proto named `*_nm` is a
length, 61 of them (`min_area_nm2`, an area, isn't so named), so that the units'
squares, a length over a width, are a ratio of lengths, by the user's decision
of 2026-11-19, a number as like units cancel ("A square, `sq`, is a number,
..."). A bench reads no `pdk()`, as it reads no `process()`: a bench measures
what is simulated, and the checks that read a spec's hooks build its fixtures
without the descriptor. So a figure of a fixture's that a Python spec chose by
the PDK's name is the block's requirement on each PDK, as the folded cascode's
inputs' level, the stage's virtual ground as a fraction of the supply
(`input_level_per_supply`), which its Python spec took of a table by PDK and
reads of its requirements since its port. Where the Python spec read a class's
width as `fixed_width_nm or min_width_nm`, the spec of data reads both as the
descriptor states them and takes the larger, `max(...)`: a fixed width is at
least the least, as pdk.py and pdk_classes.rs refuse a resistor narrower than
the least, so the larger is the width at which the class draws a resistor that
states none, with or without a fixed one, the same double. *Rejected:* Python's
`or` (a fallback on a value's truth, of no other use, by which 0 means unset); a
width of Ledare's beside the descriptor's fields (a figure that the descriptor
doesn't state, in a path of its fields); the descriptor's integers all numbers
(the squares would be a length over a number, a length, which no sheet
resistance makes a resistance); `*_nm` read as lengths in every message (only
the descriptor names its lengths so; a block's parameters state an exact length
as `ledare.Length`); a word for each kind of class,
`resistor_class("poly_high")` (one word reads every field of the descriptor, as
`p()` reads the parameters').

**A bench's and a spec's expressions read the block's source schematic through
the word `schematic()`, the circuit that its generator makes of the variant's
parameters on the PDK, never the netlist extracted from its layout: a MOSFET by
its device's name and its multiplier, a number,
`schematic().mosfets["M3"].multiplier`, in any expression, a hook's too.** The
mirror bank's outputs weigh 1, 1, 2 and 4 of its reference, each its
transistor's multiplier over M0's, which its Python bench read from the circuit
(`outputs(dut)`, commit fece5a387) so that the bench restates none of what the
schematic says; its bench passes each type each output's weight as
`schematic().mosfets["M3"].multiplier / schematic().mosfets["M0"].multiplier`.
The check's `dut` program writes the schematic's package into the block under
test (`BlockUnderTest.schematic`), the one that `block_under_test` is given of a
schematic and of a block extracted from its layout alike, as `outputs(dut)` read
`dut.schematic or dut`, so the word reads the same before and after layout, and
a sweep's variant its own; the runner reads it of that copy
(`Messages.with_mosfets`), and the checker holds each name to its MOSFETs
(`Schema::with_mosfets`), refusing at the read one that it lacks, another field,
a MOSFET by a position, another kind of device and the word alone, each saying
what the word reads. A hook reads it as any expression does, as the schematic is
no simulated figure, and the hooks are given it (`_hooks.Hooks`). It reads what
its first user needs, MOSFETs' multipliers, a whole number each, and another
device's or field is added at the port that first needs it (the user's decision
11). *Rejected:* the weights stated in the bench, `weights = [1, 1, 2, 4]` (a
restatement of the circuit's ratios, which commit fece5a387 moved out of the
bench); the types reading the circuit themselves, each output's transistor and
its drain's ammeter (a fixture that carries an extracted block's source
schematic beside its netlist, the protocol's `Annotated`, and a role kind of a
schematic's device, for what one word reads).

**A spec's expressions read the layout's coupling into a sensitive net,
`layout().coupling["ibias"]`, a map by aggressor of the capacitance that the
extracted block's wiring couples into the net, as dut's `coupling` gives it
(generated in F; a check uses the unit that the block under test states); and an
expectation's value of the sum of several figures is `sum(...)` of one path
across a collection, one measurement,
`at_most(sum(abs(layout().coupling["ibias"])), r().max_ibias_coupling, label = "ibias_coupling")`.**
The mirror bank's spec bounds the coupling into its bias input from every
aggressor, its Python's `sum(abs(c) for c in self.coupling("ibias").values())`.
The map is `dut.coupling`'s, of each of the source schematic's sensitive nets, a
bias port's too: a mirrored net's less what couples into its image, 0 of each
aggressor before layout; the check's `dut` program writes it into the block
under test (`BlockUnderTest.coupling`) as dut's `coupling` computes it of the
same block (`wiring_coupling`), and a sweep's variant carries it where its tests
read it (`LayoutReads.coupling`), of its schematic or its extracted block, so
that a schematic-only variant reads 0s and draws no layout for it. An
expectation reads a net's map across its aggressors in `each(...)`,
`worst(...)`, `sum(...)`, `greatest(...)`, `least(...)`, `peak_to_peak(...)` and
`greatest_to_least_ratio(...)`, as it reads a measure's map, by its keys sorted,
or one aggressor's, `layout().coupling["ibias"]["outa"]`; the checker types each
in F and refuses the map of nets read alone and a net's map read outside a value
of several, and the runner refuses a net that isn't sensitive and an aggressor
that couples nothing into it, naming those that are. `sum(...)` stands beside
`each` and `worst`: the value's expression of one path across a collection, read
at each element as theirs is, and added in the collection's order, as a Python
spec's `sum` adds a comprehension's floats, with CPython's compensation since
3.12 (`builtin_sum`), so that the report holds the Python's figure to the bit;
its label names no key, and it is refused where `each` and `worst` are, of a
dict, beside either, and of a statistic of Monte Carlo samples, an estimate,
which it doesn't add, and the runner refuses it of a collection of none. The
model holds the flag beside the value (`Expectation.sum`). *Rejected:* a figure
of the framework's, the sum of a net's couplings' magnitudes,
`layout().coupling_magnitude["ibias"]` (a figure shaped for one spec: the double
tail weighs each aggressor's coupling by its swing); `sum` as a function of any
expression (a reduction that only an expectation's value of several needs, which
the checker types as theirs); a word of its own, `coupling("ibias")` (the
coupling is the layout's, as its area is, which `layout()` reads, and which
reaches a sweep's layout reads as the area does).

**An exact length, a field of `ledare.Length`, reads as a quantity of length in
nm, its whole nanometres as `units.length_nm` reads them, nm as stated and um
times 1000 rounded half to even and refused off a whole nm, by the user's
decision of 2026-11-19.** The voltage divider's units' length is one, which its
estimate divides by the width; a quotient of two lengths is a number, of `m/m`,
which a sheet resistance in `ohm/sq` makes a resistance ("A square, `sq`, is a
number, ..."). The checker types it in `m`, its dimension, and refuses reading
its fields, `p().unit_length.um`, which would read 0 of a length stated in nm. A
`ledare.Ratio` reads as nothing yet. *Rejected:* a number of nanometres (the
user's choice: a length as a quantity, which its dimension types); `.nm` read as
its whole nanometres (a path of the message's own field that would mean more
than the field).

**An expectation's label is ASCII letters, digits, `_` and `-`, with `{}` where
`each(...)`'s key stands, by the owner's decision of 2026-12-09.** The view's
selectors, `result:<test>/<label>@<condition>` in `--focus`, a link and a page's
hash, and its row ids name a line by its label, and a label that held their
delimiters, `/`, `@` and `:`, or space, which a selector is trimmed of, made the
command line and the page read one selector apart (`offset@hot` a row to one and
`offset`'s condition to the other), and every name need an escape. `{}` stands
in `each(...)`'s label alone, once, as every other form is one measurement, so
that a label of one value, `foo_{}`, reads as no template of rows. The reader,
as `spec_fmt` reads a file, and the checker of a model, as a GUI edits it
without one, refuse any other label alike, naming it and the characters or the
form (`names::label_refusal`, `Measured`); every label of the repository's specs
was of them. A key that only the run knows, of a result's map or a repeated
named message's name, is any string that a measurement type writes, so a label
that `{}` expands at run time may hold any character, which the view escapes in
that row's name alone ("A spec check's results are shown by
`<block>_<pdk>_verification_view`, ..."); a net's name, an aggressor's key,
holds `.`, `[` and `]` beside a label's characters, and no delimiter.
*Rejected:* any characters, with an escape of every name (what the view did:
each parser of a selector, the command line's and the page's, held to one escape
of any text); a run-time key held to the same characters (a measurement type's
keys are its own, which the spec names none of).

**An expectation's value of several figures is `each(...)`, each figure held to
the limit as a measurement of its own, labelled by its key in the label's `{}`,
once, `label = "{}_voltage"`, or `worst(...)`, every figure held to it as one
measurement of the one nearest failing, which records its key and their count
(`ledare.Every`), its label without `{}`; the figures are an expression with one
path of a measure's result across a collection, every element's figure, or, of
`each`, a dict written in the file; it is the whole value, and the limit is one
for every key.** A path reads across a collection where it names a map, a list,
or a list of named messages, without reading one element of it: across a map of
quantities, `each(curve.linearity)`, each key's figure; across a list,
`each(curve.current_budget)`, each position's; across a range of a list's
positions, `worst(cycles.cycles[1:].decision_time)`; and through the elements to
each one's field, `each(step.outputs.settling[0])`, each output's first
settling, and to their elements by a key or a position. Its keys are a map's,
sorted by their code points ("A spec reads a result's map in an order that it
states, ..."), a list's positions from 0 in its own order, a slice's positions
in the whole list, as Python's slice keeps them where a Python spec wrote
`start` (the user's decision 12), so `cycles[1:]` is keyed from 1, and named
elements' names in their list's order; a dict written in the file keeps its
written order. An index is an integer literal, from the end where it is
negative, as Python's, `outputs.absolute_error[0]`, `steps[-1]`; a slice is a
range of integer literals or nothing, without a step, `[1:]`, `[:3]`; a map is
read by its key alone. In a statistic the path crosses each sample's or case's
figure, `each(3 * sigma(curves.linearity))`, each key's statistic of the
samples' figures at that key, whose keys are the same in every sample; the
expression's other operands are figures as any expectation's are, so that
`each(levels.voltages / 2)` is each key's half. A value reads one path across a
collection, written whole, its slices and the fields after the crossing
included, which the checker and the runner each compare whole: the same path
twice is one, `each(step.errors + step.errors)`, and two paths are refused, of
one collection or of two, `each(curve.outp - curve.outn)` or
`each(errors[1:] + errors[:1])`. It is Python's `each` and `every` of a mapping
or a list that a spec built, as
`each({name: g.threshold.worst for name, g in gradients.items()})`, the
comprehension's one name the collection's element, written as the path that
reads it, which the user's decision 13 asks for, a field read across a repeated
message and a map, its meaning stated. Built in three steps: the map's end,
`each(headroom.voltages)`, at the resistor-load preamplifier's port, for its
bias nodes' voltages and their ranges; the dict, at the Miller OTA's, for its
gain and phase margin at its output's ends, its Python's
`each({end: loop.dc_gain for end, loop in ends.items()})`; and the crossing of a
map, a list or a range anywhere in a path, indexes and slices, `worst` (first
named `every`, renamed to `worst` in proposals/done/spec_reductions.md, step 1,
so that `each` and `worst` say what they record without sharing a synonym), and
statistics per key, at the current DAC's, for its every code's current,
`worst(curve.current_budget)`, its linearity's spread and gradients by code,
`each(3 * sigma(curves.linearity))`; at the mirror bank's port its outputs'
spans, `each(curve.outputs.low)`, and spreads,
`each(3 * sigma(points.normalized_ratios))`, read the same way, its step's
errors and settling a dict of the three outputs that the step doesn't step, and
at the comparators' their cycles after the first,
`worst(cycles.cycles[1:].reset_level)`. The model holds the value's expression
and the `each` or `every` flag, or a dict's entries, `Binding`s, beside `each`
and in place of the value (format.proto), which the printer writes as the call,
a dict in its order; a path's parts hold a key as `[key]`, a position as `#n`
and a range as `#a:b`, which no file writes (`index_part`, `slice_part`). The
checker types the crossed path's element's figure (`schema::read_path`,
`Crossed`) and the expression as an expectation's value of it, refusing: a path
across a collection outside `each(...)`, `worst(...)`, `sum(...)`,
`greatest(...)`, `least(...)`, `peak_to_peak(...)` and
`greatest_to_least_ratio(...)` ("A spec's expressions read the layout's coupling
into a sensitive net, ..."), or of what is neither a measure's result nor the
layout's coupling into a net, the block's parameters, its requirements, the
condition and the PDK's descriptor; a path across two collections, and two paths
across a collection in one value, each written whole; a slice of a map, a
slice's step, a position of what is no list, a key of a list, a position that is
no integer, a named list's element by its position; a value that reads across
nothing; `worst` of a dict, and `{}` in its label; a dict's key that is no name,
twice, a dict of none, and figures of two dimensions; and a model's entries
without the flag or beside a value, or both flags. The runner finds the crossed
collection of each sample's or case's result (`scope::crossing`), refusing
samples whose keys differ and a position past a list's end, and evaluates the
expression once a key, the path read at that key's element, in its statistics
too, recording each key's measurement, or every key's one, through the
expectation core's `Each`, `Every` and `Expectations`, as spec.py's `each` and
`every` did, and keeps those recorded before one whose record raises, as of
samples that spread by none, beside the test's error, as spec.py's
`_all_recorded` appended each before it recorded the next, so that the report
holds the Python's measurements and summaries. A limit of each key's own, which
the mirror bank's ratios need, each output's centre its weight, is a bound of an
`each(...)` expectation's limit written `each(...)` of a path of a measure's
result across a collection,
`within(each(point.ratios), each(point.weights), relative = r().max_ratio_error, label = "ratio_{}")`,
as spec.py's `each` took a mapping of one to each key: any of a limit's bounds,
a tolerance's too, the model marking it (`Expression.each`), the checker typing
it as the value's path (one path, of the value's dimension, a quantity), and the
runner evaluating it key by key into the expectation core's `PerKey::Own`, which
refuses keys other than the value's, as it refuses a Python mapping's; the
reader refuses a dict or anything but one path in it, and the structure a bound
so marked outside an `each(...)` expectation's limit. Beside `sum(...)`, the
collection reductions `greatest(...)`, `least(...)` and `peak_to_peak(...)`
(proposals/done/spec_reductions.md, step 3) take `sum`'s operands as an
expectation's or derived value's whole value (flags `greatest`, `least` and
`peak_to_peak` on `Expectation` and `Derived` in `format.proto`), refusing
arithmetic, limits, Monte Carlo estimates (and inside `derived`, any statistic),
formulas, nested reductions, dict literals, `is_true`, `{}` in labels and (at
run time) empty collections; `greatest` and `least` keep their operand's unit
and `peak_to_peak` is typed by `quantity::difference_unit` (`K` of `degC`, `dB`
of a level, matching `within`'s tolerance and subtraction, leaving plain `dB`
quantities without an `Estimate.difference` guard so requirements stated in `dB`
check cleanly). In the runner (`Reading::reduce`), members are evaluated with
`quantity::evaluator::evaluate_allowing_nonfinite` so that non-finite member
figures (`NaN`, `±inf`) flow into the reduction rather than failing in
`evaluate`, converted into the first member's unit and ordered by the
collection's order (map keys sorted by Unicode code points, list or slice
elements in list order keyed by position in the whole list from 0, repeated
named messages in list order keyed by `name`): ties pick the first member in
that order (including `-0.0` vs `+0.0`), any `NaN` member makes all three return
`NaN` and sets `CollectionReduction.nan` to the first `NaN` member (leaving
`greatest` and `least` unset), and all-same-infinity `peak_to_peak`
(`inf - inf`) returns `NaN` with both `greatest` and `least` naming the first
member and `nan` unset. `Measurement.collection_reduction`
(`CollectionReduction` and `ReductionKind` in `measurement.proto`) uses explicit
`optional string` presence so an empty map key `""` stays distinct from unset,
is populated only on direct collection-reduction expectations (leaving scalar
expectations that read a derived collection reduction unset, so existing reports
are byte-identical), and is shared directly with step 5's condition-reduction
group members. *Rejected:* a loop of expectations (as "Values that the report
names apart ..." rejects); an `each` of an expression of two paths across
collections, `each(curve.outp - curve.outn)` read as each code's difference, or
`each(errors[1:] + errors[:1])` (each path's keys would have to be aligned with
the other's, a map's with a list's positions or a slice's with another slice's,
which the expression doesn't say); a comprehension,
`each({k: v.worst for k, v in m.items()})` (names bound inside an expression,
which the format's names don't have, as "A statistic reads one figure of its
population, ..." rejects); a `start` keyword (decision 12: the slice says which
positions, and keeps them); `each` of a list of expressions written in the file,
keyed by position (the figures' names are the keys, which the labels read); the
map's order unstated (a protobuf map has none); a written dict's keys free text
(a key names a measurement in its label, as a measure's name does); an
expectation for each figure in its place (the Python spec's one requirement of
many figures would be written once a figure, its limit too).

**A spread by ratio is `greatest_to_least_ratio(...)`, the greatest over the
least, a reduction of its own kind beside `peak_to_peak(...)` of its operands,
across a collection or over a test's conditions, whose members are of one kind,
linear ones positive and finite and those in dB or levels finite, each that
isn't refused naming it (proposals/done/decibels_and_ratios.md, "A spread by
ratio", step 6).** A gain's variation over temperature is a ratio, and
`amplitude_db` of its `peak_to_peak` is the level of an amount, −38.4 dB of a
difference of 0.012, which passes any limit above it: the word that means the
ratio is what a review tells from that. It is the flag `greatest_to_least_ratio`
on `Expectation` and `Derived` (format.proto), as `peak_to_peak` is, and its
record is `ReductionKind.GREATEST_TO_LEAST_RATIO`, a collection's
`CollectionReduction` and a group's `ConditionReduction` with the two members
that set it, which a report's words and the verification view say as "the
greatest-to-least ratio". Of linear members it is their quotient, in the unit
that the evaluator gives a quotient of their unit by itself
(`quantity::quotient`; `1` of `1`, a number of numbers), so `A/A` of currents,
the quotient as written, which is of no dimension since like units cancel (step
5), as `(V/V)/(V/V)` of gains is; of members in dB or levels it is the greatest
less the least, in dB (`quantity::difference_unit`), which is their ratio. What
it takes and gives is one module, `spec_format::ratios` (`RatioOf`,
`member_refusal`, `mixed_refusal`), by which the checker types it and the runner
evaluates it, so that a refusal says the same before a run and in it. The
checker refuses at its argument a temperature in `degC`, whose ratio depends on
where its zero is, and a compound unit with a logarithmic part
(`quantity::compound_logarithmic`), which takes no arithmetic, as every kind is
known before a run. The runner refuses a member's value, a linear one that isn't
positive and finite and one in dB or a level that isn't finite, -inf dB of a
ratio of 0 among them, and a member of another kind than the first's, a level
among linear figures, which the other reductions convert into the first's unit,
as the first would decide between a quotient and a difference in dB; each
refusal names the member as given, a collection's by its key and a group's by
its point and sample, as a member that gives no value is named. So it records no
member that is no number, where the other three do (`CollectionReduction.nan`),
and its value is never one; a spread past the doubles' range of finite members
is refused. In the verification view a margin in dB of one is written beside a
percentage only where its members are levels against a reference whose unit a
group's record has (`ConditionReduction.member_unit`;
`statistic::margin_ratio`), a power's of `dBm` and an amplitude's of `dBV`, as
their unit says it; of members in plain dB, whatever word made them,
`power_db(...)` or `amplitude_db(...)`, the margin is written in dB alone and
ranked as an amplitude's, as every margin in plain dB is ("A spec check's
results are shown by ..."). A cell of any reduction across a collection says the
members that set it, in the report's words (`Cell.reduced`), as a cell of
`worst(...)` says its member. *Rejected:* a member that is no number recorded as
`peak_to_peak` records it (the proposal holds every member that a ratio doesn't
take to one rule, refused naming it, and a negative member, which `abs` mends,
can't be recorded as one that fails, as its ratio passes every limit above it);
the members' magnitudes taken unasked (`abs(...)` states that its writer means
them, and a sign that a run gives is no spec's text); a quotient's unit reduced
to a number (step 5's, which keeps a unit's text); a member over conditions
named by its position among the group's (a point is what the author reads); the
kinds' rules in the runner alone (a spec of a temperature in `degC` would
simulate before it was refused); the name `spread_factor` ("spread" is `sigma`'s
word, proposals/done/decibels_and_ratios.md, "Open questions"); every margin in
dB of a spread written as an amplitude's percentage (a spread of powers 3 dB
under its ceiling would read +41.3 %, where it is +99.5 %); the ratio of members
in plain dB read from the word that makes them, inside the spread or through a
derived value that it reads alone, as the view did before (the rule of "A spec
check's results are shown by ...").

**A test's intermediate figures are `derived = [name := expression, ...]`
(`Test.derived` / `message Derived` in `format.proto`;
proposals/done/spec_reductions.md, step 4), typed in written order, evaluated
lazily once per condition without recursing across derived entries, and never
recorded as measurements; each derived value holds at most one reduction, and
every static, planning and view pass that inspects what an expectation reads
walks transitively through `derived`.** Step 4 introduces test-local named
figures between `measures` and `expect` so a test can share an expression across
expectations or stage two reductions across two expressions (needed by steps
5–7, e.g. `kick := greatest(cycles.cycles.kickback)` before reducing `kick` over
`common_mode`). `message Derived` holds `name`, `place`, `value` and the
collection-reduction flags (`sum`, `greatest`, `least`, `peak_to_peak`,
`greatest_to_least_ratio`) mirroring `Expectation` (no `doc`, matching `Measure`
and `Formula`), read via `labelled` and printed on one line where it fits
(omitted when empty). Every derived entry collapses to a single figure: plain
expressions refuse unreduced collections, collection reductions stand only as
the entry's whole value (refusing `each` and `worst`), and the one-reduction
rule applies strictly to `derived` entries — each `derived` entry holds at most
one reduction (at most one statistic call, and no collection reduction wrapping
any statistic) — while outside `derived`, every expectation form previously
accepted on `main` stays accepted (including arithmetic combining gradient
sensitivities,
`sum`/`greatest`/`least`/`peak_to_peak`/`greatest_to_least_ratio`/`each`/`worst`
around a gradient sensitivity, gradient sensitivities in limits, and
`each`/`worst` around Monte Carlo statistics). Nothing reduces a Monte Carlo
estimate (directly or through a derived value), and a limit's bound likewise
refuses a derived Monte Carlo estimate while `is_true(...)` refuses derived
values altogether (they hold figures, not booleans). Name clashes are refused:
duplicate derived names within a test, derived names colliding with a spec
formula (`unshadowed`) or with a measure of the same test; framework words
(`layout`, `max`, `greatest`, ...) stay valid derived names under Stick's rule
because framework words are called (`layout()`), and distinct tests may reuse
derived names. Self-references, forward references and unread derived values are
refused (matching formulas: an entry read by an unread entry is considered read,
leaving only the unread entry diagnosed). In the runner (`Reading::derived_get`
in `ledare/spec/runner/evaluation.rs`), derived entries evaluate lazily on first
read and cache per condition in a `RefCell<Vec<Option<Result<Figure, String>>>>`
using an iterative dependency stack (matching `Values::get`, no recursion);
`Reading::inline_literals` skips any formula name shadowed by a measure or
derived entry, and `Evaluation::derived` exposes the same cached evaluator via
`DerivedCache` so the view never duplicates runner semantics. Every pass that
inspects what an expectation reads now walks transitively through
`test.derived`: `spec_format::reachable_expressions`,
`expectation_reads_layout_size` and `test_reads_layout_size` (used by
`Checker::test` to refuse `layout().area`/`layout().width` beside measures, by
`plan::needs_layout`, and by `runner_extension.rs::layout_reads` for both
`LAYOUT_SIZE` and `COUPLING`), `limit_units.rs` (above), `view/spec/fill.rs`
(`expectation.measures`, `expectation.reads_layout`, `member.measures`,
`readers`, `curves::calls`, `op.rs`, `select.rs`, and an `Unavailable` note
naming `"derived by the test, as <name>"` for limits reading a derived value),
and `view/spec/results.rs` (splicing only derived entries carrying a
`Population::MonteCarlo` statistic into `Results::samples` for both bare aliases
and compound expressions such as `3 * spread`, `abs(mu)` or
`abs(mu + gradient_offset)`, explicitly selecting the Monte Carlo statistic, and
delegating non-estimate derived evaluation in `sample_figure` and
`eval_number_at` to `spec_runner::evaluation::Evaluation::derived` so derived
values — including gradient sensitivities and collection reductions — produce
the same histogram and axis as their inline forms). *Rejected:* letting a
derived name shadow a spec formula or test measure (ambiguous and error-prone);
permitting unread derived values (inconsistent with spec formulas and dead code
in specs); applying the one-reduction rule to expectations outside `derived`
(would refuse forms `main` already accepts, including combining gradient
sensitivities or reducing a gradient sensitivity across a collection);
permitting two reductions inside a `derived` entry (violates the proposal's
one-reduction rule and hides multi-stage reductions that steps 5–6 separate);
maintaining a second derived-value evaluator inside `view/spec/results.rs`
(diverges from runner semantics on gradient sensitivities and duplicates
collection-reduction logic); evaluating all derived values eagerly per condition
(would fail on unused/errored entries or waste work when an earlier error stops
evaluation); propagating `Measurement.collection_reduction` onto a scalar
expectation reading a derived collection reduction (the proposal reserves the
reduction record for a reduction's own expectation); refusing framework words as
derived names (breaks Stick's rule that called framework words stay outside the
value namespace).

**A reduction over a test's conditions is `greatest(...)`, `least(...)`,
`peak_to_peak(...)` or `greatest_to_least_ratio(...)` with `over`, the axes that
it collapses, and `per`, those that it keeps,
`peak_to_peak(op.currents["VDD"], over = "temperature", per = ["corner", "supply"])`,
which name each axis that its argument varies over once, and no other; what
reads its result varies over none of the axes that it collapsed; and the runner
holds its groups to cover the same points of the collapsed axes, at least two,
where it plans, before any solve (proposals/done/spec_reductions.md, step 5; the
spread by ratio, proposals/done/decibels_and_ratios.md, step 6).** The
comparator's kickback asked for a spread over its input, and the proposal
answers a class: a declared set of a test's points reduced to a figure. What is
implicit may only make a check stricter, so a reduction names every axis that
its argument varies over in one of its two lists, `per` left out only where it
keeps none, one value of the whole test, and a test that later sweeps another
axis that the argument varies over, as a measure's figure varies over every axis
of its test's, makes the reduction an error until its author says which list the
axis is in; a reduction of what doesn't vary over the new axis, as of
`condition().temperature` beside an added supply, stays as it was. The model
holds `AxisNames over` and `AxisNames per` on `Expectation` and `Derived` beside
the four words' flags (format.proto), each its names written in place,
`Reference`s, or a spec's formula of a list of axes' names by its name, a
formula's kind of its own (`Formula.axes`, `kept = ["corner", "temperature"]`),
which `over` and `per` alone read; the printer writes one name as a string and
several as a list, so a list of one prints as its string, and `over = []` and
`per = []` are refused, so that each reduction has one canonical text; and `per`
stands beside `over` alone. `sum(...)` takes neither, as corners are no
population. The axes are computed once, in `spec_format::axes`, which the
checker and the runner share: of the condition's own, `corner`,
`passive_corner`, `temperature` and `supply`, each that any product of a test's
conditions states, a product that states none at its nominal value; of the
block's own, each that every product sweeps, a sweep's name or a table of
points', whose columns are read and are no axes (`TestAxes`); a test in which
only some products sweep one holds no reduction over conditions, refused at the
reduction. A measure's figure varies over every axis of its test's, a read of
the condition over the axis that it reads where the test has it
(`condition().vdd` and `.supply_scale` the supply, `.temperature` the
temperature, `condition()["x"]` the axis that assigns `x`), a formula over what
it reads, itself or through the formulas above it (`Formulas::condition_reads`),
and a derived value that a reduction over conditions gave over its `per`, with
its `over` and what its argument collapsed collapsed (`Reach`). The checker
holds each name that an expression reads, a derived value's, and an
expectation's value and its bounds together, as operands of one comparison, to
vary over no axis that a reduction among them collapsed, refusing each at its
place; of a value that is a reduction over conditions the reduction stands as
one operand of its `per`. A reduction's argument is a figure at each condition:
a path across a collection is refused in words that point to a derived value,
`kick := greatest(...)`, as an expression holds one reduction; a statistic of
Monte Carlo samples, itself or through a derived value, is refused, as nothing
reduces an estimate, in words that point to a reduction of each sample in a
derived value, which a statistic reads ("A statistic reads a derived value of
each sample, ..."), and one of the gradients' cases for good. Each refusal
stands at the name or the formula that it is about, and one that names nothing,
an axis named in neither list, at the argument; a derived value refused so is
read by what reads it as one that didn't check, so that one fault is one
diagnostic. `supply` joins `names::CONDITION_OWN`, so that no axis of a block's,
a sweep or a table of points by its name, is named as one of the condition's
own, which `over` and `per` name; a column of points, which they never name, as
a table is an axis by its own name alone, takes `supply` as it did before
(`names::column_refusal`), so that a spec that main read reads the same; beside
the condition's own supply of `supplies(...)`, `over` and `per` name the axis,
which the checker resolves before a column of its name, and
`condition()["supply"]` reads the column. *Rejected:* `supply` refused of a
column too (a spec that read its column so would break, for no name that a
reduction reads); a column named `supply` refused only where a reduction names
the supply (no reduction reads a column, so there is nothing to tell apart). The
groups' rules need the resolved conditions, the PDK's cap among them, so the
runner holds them in `plan::plan`, after each test's conditions resolve and
before any call is made (`groups.rs`): a point of an axis is its value as
resolved, a supply above the cap at the cap, a corner by its name, a temperature
in degC, a sweep's value converted into the unit of the test's first
condition's, so that two values equal in one unit are one point, and a table of
points' row by its columns'; groups stand in the order of their first conditions
and a group's members in theirs, the order by which a tie and a value that is no
number are named; a test whose resolved conditions hold one point twice holds no
reduction over conditions, as a group has one member a point; and every group of
a reduction covers the same points of the axes that it collapses, by their
values, and at least two, each refusal naming the groups and their points.
*Rejected:* `over` alone, or the kept axes alone (a test that later sweeps
another axis would change the reduction without a word, as the proposal's "Not
proposed" says); a list of one kept as written beside a string (two canonical
texts of one reduction); `per = []` for a reduction that keeps nothing (a second
spelling of leaving `per` out); the groups' rules in the checker (the checker
doesn't resolve conditions on a PDK, whose cap makes two supplies one point);
the runner's own computation of what an expression varies over (two
implementations of one rule, which the plan and the report would read apart from
the checker's); a refusal of each operand that varies over a collapsed axis by
the operand's whole expression (a name is where the author looks, and a derived
value names its own); a reduction over conditions of a path across a collection
read as each element's reduction (two reductions in one expression, which the
proposal reads as a derived value's and then the spread's).

**A reduction over a test's conditions is held at each group of the axes that
its expectation keeps, a case of the check of its own, evaluated from the
planned inputs of the group, and its measurement records the group's condition,
with the kept test axes and the nominal values of undeclared built-in axes, and
the record of every reduction over conditions that it reads
(`Measurement.group`) (proposals/done/spec_reductions.md, step 5).** An
expectation whose value or a bound reads a reduction over conditions, itself or
through derived values (`axes::reads_over_conditions`), is held at each group of
the axes that its value and its bounds keep, the operands of one comparison: a
case each, named by its test, its label and the group's index,
`<class>.test_<name>.<label>[<index>]`, which the report action deals with the
conditions' cases by their sorted names, each case by its position in the
check's list of them, so that two expectations' groups of one label, two cases
of one name, are dealt and run apart (`Shard::dealt`); its test's conditions'
cases keep their names and their order and run its other expectations, and a
test whose expectations all read one has none. A shard's report holds a test's
groups' measurements after its conditions', of each such expectation in its
order, each group in the order of its first condition. A case
(`Evaluation::group`) reads at the group's first condition what its expectation
reads beside its reductions, which varies over none of the axes that they
collapsed; a reduction reads its argument at each member's first condition, the
calls of the test's condition index, its measures and samples, and an earlier
reduction at the group that the member is of, each group of each once a case,
cached by the derived value and its group's first condition. A member's value
keeps a value that is no number, as a collection's member does; one that has
none, of a call that failed or a figure that its type left unset, fails the
reduction and with it the case, which records the test's error at the group's
condition, naming the reduction's group and the member's point, as an
expectation's error at a condition does, as the proposal's "Its plan" allows,
and with the label of the expectation held at the group, the group's conditions
and the expectation's position among its test's (`TestError.label`,
`TestError.group_conditions`, `TestError.expectation`), as two expectations'
errors at one group have one condition, which a reader would take one for the
other by; a group's measurement records the expectation's position too, and of
`each(...)` its member's key, of a dict that it writes or of the collection's
keys that only the run knows (`Group.expectation`, `Group.key`), as a label is
no expectation's identity, two expectations sharing one or a `{}` template
having its keys at a run alone, so that a reader tells a group's expectation,
its groups and its errors by the record and never by a label's words; the
members' values are of one kind, each in the first's unit, which the record
keeps apart from its value's (`member_unit`), as a spread of a temperature is in
K and its members in degC. The members' order, which names a tie and the first
that is no number, is that of their first conditions in the test's resolved
conditions, the order in which conditions.py lists them, as a collection's is
its keys'; the value and its greatest, least and no-number member are a
collection's reduction's (`reduced_over`, as `reduce_of`), and of
`greatest_to_least_ratio` a member that it doesn't take fails the group's case,
naming the member's point, and of each sample its sample ("A spread by ratio is
`greatest_to_least_ratio(...)`, ..."). `Measurement.group` (`Group`) holds the
kept axes, in the order of the condition's own and then the block's by name, the
group's conditions by their indices, and each reduction over conditions that the
expectation reads (`ConditionReduction`), each group of each once, appended when
it is first read, before its members are read, and reused by its position when
read again, so that a member names the records that it reads by their positions
(`ConditionMember.reads`), an earlier record's or a later one's:
`[widest, spread, spread, narrowest]` of `at_least(widest, narrowest, ...)`
where both read the two groups of spread, narrowest's members naming spread's
two records before it; of a key of `each({...})`, of the records that the case
read, those that its value and the bounds read, with those that their members
read, in that order, each member's reads renumbered among them (`read_by`), as
another key's value's are another measurement's
(proposals/done/spec_reductions.md, step 6, of the mirror bank's four drifts,
which each key read alone); a derived value, evaluated once a reading, reads
again the records that its evaluation read each time that it is read
(`Reading::read_again`), so that a second key or a bound that reads it from the
cache keeps them too; and its calls follow from its conditions' indices; of
each, its kind, the derived value that it gave, its `over` and `per`, its
group's values of `per`, its value and unit, its members' unit, and every
member, its point of the collapsed axes, each written, a nominal one too, the
test's conditions that have it, its value, and, where its argument is a derived
value of a collection's reduction read alone, that reduction's record
(`CollectionReduction`), which a reading of the derived value keeps for it; the
positions of the greatest and the least, or of the first that is no number. The
measurement's condition is its group's first condition's as a report records
one, but each axis of the test's that the group doesn't keep absent and a kept
passive corner written, the typical one too (`group_condition`), so that of the
condition's own axes that the test doesn't state it keeps the nominal values,
which every condition of the test has. Its readers take it: summaries and merges
by test and label, but a label of two kinds, which they refuse (below); the
report's words say a group's measurement by its record
(`describe_group_condition`), the axes that it keeps and then every axis that
its reductions collapse, "ss, vdd 1.62 V, over temperature", "over input";
`describe_condition`, which an error at a group's condition, of no record, is
said by in the report's words, the datasheet, the sign-off table and reading.py,
writes the corner, the temperature and the supply that a condition lacks after
the rest, and of a collapsed passive corner or axis of the block's own nothing,
which the error's message names; the datasheet counts a group's evaluations as
groups, "5 groups", and says what its worst is in a sentence of its legend where
a row is a group's, and a sweep's table in a sentence of its legend where a
column is, "'!n': fails at n groups", so that a table of none keeps its bytes;
the spec test's summary counts them as groups, in its words of what it reduces,
"at each corner (1 group): ...", beside its line of an `after_layout` subset's
conditions, and its diagnostics too, "falls short at 1 of 3 group(s)", "meets
its limit at all its 3 group(s)", whose words of a label of conditions keep
their bytes. A label's evaluations are of one kind, at each of its test's
conditions or at groups of them: the checker refuses a label that an expectation
held at conditions and one held at groups share, at the later, and keeps one
that two of one kind share, so that a label's count is of one noun and its line
in the view of one kind; of `each(...)` it holds each label that its keys give
where they are known before a run, the keys of a dict that it writes or of a
dict by key that it reads, whose keys are the collection's (`labels_known`), and
of keys that only the measurements know the run refuses a label of two kinds
before it summarizes it, its test's error and no summary, as it refuses one of
two units (`summaries::unit_problems`), in every shard's report and every
merge's. A refusal of either, whose line is its label's, records the label, and
of one expectation held at groups alone that expectation's position
(`TestError.label`, `TestError.expectation`), and is made again of a merge's
measurements and its shards' summaries' worsts, keyed by test and label, its
units in their sorted order, so that shards that each refused it, merged in any
order, say it once and alike (`summaries::refusals`, `record_refusals`). A
test's `after_layout` subset of its conditions, which the check after layout
runs alone ("A test may narrow its post-layout conditions ..."), runs each group
of each of its reductions over conditions whole or not at all, which the plan
holds on both checks, as it holds the subset itself, before any solve
(`groups::whole_after_layout`): after layout a group covers the points that it
covers before layout, one claim under its label at both stages, the subset
dropping whole groups alone; the check after layout deals and runs the group
cases of the groups that it runs, their conditions by their indices in the full
list, beside the subset's conditions' cases. *Rejected:* a group of an
`after_layout` subset over the points that the subset keeps (a spread over fewer
points after layout would be another claim under its label, which its value
could only shrink); a label of mixed kinds counted as evaluations (each reader
would tell the kinds apart by every measurement, where the summary's worst tells
them by one, and the view's line would hold conditions' cells and groups both,
which it shows apart); an `each(...)` over keys known only to the run refused
beside any expectation held at groups (it would refuse what no key collides in),
or its collision left to the readers (the rule would not hold); a merge's
refusals told apart by their words (two shards in two orders of units would say
one refusal two ways); the expectation evaluated at each of its group's
conditions and the worst kept (a group gives one value, which its conditions
share); a group's error recorded as a measurement of no value (a value of no
unit, which the expectation core refuses, where the test's error names the
member's point); a failed member's record kept in the group's record beside a
value (a measurement that the error leaves unrecorded would hold it nowhere);
the records nested, each reduction's members holding their earlier reductions'
records (a record read by several members would be repeated); the members
ordered by their values or by their points' words (a tie and the first value
that is no number would be named by what no reader sees in the conditions'
order); a group's condition with its collapsed axes at their first condition's
values (a reader would take it for one of its test's, as the proposal's "What a
report keeps" refuses).

**A statistic reads a derived value of each sample, a reduction over its test's
conditions of one population of Monte Carlo samples' figure,
`drift := peak_to_peak(offsets.offset, over = "temperature", per = "corner")`
read as `3 * sigma(drift)`, its samples paired by their numbers across its
group's conditions; and the reduction's record keeps its shape, marked as of
each sample, and nothing of a sample's value (proposals/done/spec_reductions.md,
step 6).** A sample is one part at every condition, sample k dealing its
mismatch from k and each device's identity, so each part's own drift over
temperature is the reduction of its sample's figures, and its spread over the
parts the statistic of those; the proposal's rule, one reduction an expression
and a statistic of samples the last, stages the reduction of each sample in a
derived value. The checker types the argument of a derived value's reduction
over conditions as each sample's figure where it reads a population of Monte
Carlo samples (`Checker::sampled`, in `measured`), of one population and no
other measure of its test, itself or through the derived values that it reads
(`other_measure`), as the proposal's rule of a reduction's argument reads that
measure alone, and marks the derived value with its population
(`DerivedFacts.samples`); a statistic of the Monte Carlo kind alone reads it, as
its population, beside other such values of that population and of no other
(`Checker::in_statistic`), and beside nothing that varies over an axis that it
collapsed, the population's own figures among them, as what reads a reduction's
result reads; anywhere else it is refused at its name, "drift is a value of each
Monte Carlo sample of offsets, which an expression reads through a statistic",
as a population is, and so is an expectation's own value of the reduction, which
a statistic can't read. A statistic in a reduction's argument is refused for
good, as nothing reduces an estimate, in words that point to the derived value.
The runner reads such a statistic at its group case's reading
(`Reading::statistic`): for each sample number of the population, in a reading
of that sample (`Reading::sample`), each derived value of each sample that it
reads, whose reduction reads its members' figures of that sample at their first
conditions (`name`, `{test}/{index}/{measure}/{sample}`), each group of each
once a sample (`GroupCase.found`, keyed by the sample too); a reading of no
sample never evaluates one (`derived_get`). A member that gives no value at a
sample fails its group, naming its point and the sample, as a member's failure
does; and so does one whose value is no number or no finite one, which no
statistic of the samples takes, found among the members before their greatest
and least are taken, so that an infinity that the extreme would pass over fails
too, naming its value, its point and the sample, as no record keeps the sample's
members to name it. Its record (`ConditionReduction.each_sample`) is one a
group, whichever sample or key read it first (`GroupCase.sampled`): its kind,
derived value, `over`, `per` and group, and no value, unit, members or their
positions, as a sample's value isn't kept, its calls following from
`Group.conditions`; the words say it by the axes that it collapses, "tt, over
temperature", and `describe_group` "drift, of each sample the peak-to-peak over
temperature". *Rejected:* no record of the reduction (the measurement's words
would say "tt" alone, which reads as a condition, and the view's line wouldn't
say what it reduces); its members' points without values (a member's value
field, 0, would read as a value, and the proposal keeps no member); a value of
each sample read by another reduction over conditions, or by a derived value's
arithmetic (two reductions of each sample, which no requirement asks for, and
what keeps samples is judged through `sigma` or `mean` alone); the statistic of
each condition's samples and then the spread of the estimates (the spread of the
conditions' spreads, not of each part's drift); the samples paired otherwise
than by their numbers (sample k is one part only at its own number); a reference
of no samples, a nominal measure's figure, read at each member's condition
beside the population, directly or through a derived value (the runner could
read it, but the proposal's argument reads its population alone, and the two
forms would be held alike only by refusing both); every record that a case of
`each({...})` read on every key's measurement (a key's line would say the
reductions of other keys' values, the mirror bank's `outa` all four drifts).

**A spec's formula may bind a dict by key,
`swings = {"clk": clock_swing, "outp": output_swing}`, which an expectation's
value across a collection reads by its bare name, each element's figure times
its own key's entry, `sum(abs(layout().coupling["inp"]) * swings)`, as pandas
multiplies two Series aligned by their index; its keys are exactly the
collection's, and the run refuses a key that either lacks, naming both sets.**
The double tail's spec bounds the charge that each input's wiring couples from
every aggressor, each aggressor's capacitance times its own swing, the outputs'
a twentieth of the supply, the integrating nodes' 22.5 mV and the clocks' the
supply: its Python's
`sum(abs(c) * swings[aggressor] for aggressor, c in self.coupling(net).items())`,
in the map's sorted order. Read at each element's key, as the path across the
collection is (`crossing_figures`), the product is the Python's term, and
`sum`'s compensation ("A spec's expressions read the layout's coupling into a
sensitive net, ...") adds the terms in that order to the Python's charge, to the
bit. Its entries are expressions that the scope evaluates at the condition, as a
formula's value is, `condition().vdd * 0.05` or a formula above it, each a
quantity, of one dimension and one kind, each two, as a table's cases are ("A
table of cases chosen by an axis of the block's own is a formula, ..."), so that
a level, `dBV`, stands beside no linear `V`. The checker types the product by
the dimensions, F times V a charge, which it holds to the limit's, and types
every use at each entry's unit, as the runner reads each key's and as it types a
table's uses at each case's (`check`, `KeyedUnits`): the dicts that a value
names at their entries of one key together, as the value reads each at the
collection's key, so that a later entry's `yV` raised to the 20th power is
refused where it stands, saying at which key. It reads wherever a value reads
across a collection, in `each(...)`, `worst(...)`, `sum(...)`, `greatest(...)`,
`least(...)`, `peak_to_peak(...)` and `greatest_to_least_ratio(...)` and in a
limit of each key's own, and nowhere else: the checker refuses it read outside
one, with a field, `swings["clk"]`, by another formula, and in a bench, which
has no expectations. The keys are strings as a map's are (`Key::Map`), each
once, at least one, in their written order; the runner holds them to the
collection's before it evaluates any, both sets named, sorted, as a limit of
each key's own is held to the value's keys (`PerKey::Own`), so that an aggressor
that a layout adds isn't left unweighed and a weight that it loses isn't left
over, where the Python raised on the first and ignored the second. The model
holds it as a formula's kind, `Keyed`, its entries `Binding`s, which the printer
writes as a dict, broken where it doesn't fit. *Rejected:* a dict typed by its
first entry's unit alone (a later entry's arithmetic unchecked until the run,
`F` times `dBV` refused only as the report evaluated it); the terms written out,
`abs(layout().coupling["inp"]["clk"]) * clock_swing + ...` (added in order, an
ulp off the Python's compensated `sum`, and silent of an aggressor that a layout
adds); the Python changed first to plain addition (it moves main's figure, and
keeps the written terms' gap from `sum`); the dict written in place,
`sum(abs(layout().coupling["inp"]) * {"clk": ...})` (the quantity crate's
expression tree has no dict, which its checker, its evaluator and its printer
would carry for one use, and a formula names what the weights are); a second
path across a collection aligned with the first (the swings are no measure's
result, and two crossings are refused, "An expectation's value of several
figures is `each(...)`, ..."); a dict of a key's own value in place of a missing
key (no default, as a table has none, so that a new key is refused until the
dict weighs it).

**A functional check, once the Python's `expect_true`, is
`is_true(value, label = ..., doc = ...)`: its value a bool of a measure's
result, or `worst(...)` of a path across a collection to a bool of each element,
which a type gives as a figure of its own, as ComparatorCycles' `decided`; it
takes no limit and no guideline, and the runner records it through the
expectation core's `functional`, each condition 1 or 0, of no unit, held to at
least 1, naming the first that is false, as the Python recorded it.** The
comparators' Python specs held every cycle's decision to its input's sign, until
their ports,
`expect_true(every(map(_decided, cycles.cycles)), "correct_decisions")`, where
`_decided` is `decision == (1 if input_difference > 0 else -1)`: a Python helper
of a figure, which becomes a type's figure, as the current DAC's port decided of
its own, so that the format stays without booleans and comparisons in its
expressions (the user's decision of 2026-11-20). The checker refuses a value
that is no bool, an expression rather than a path, a population's, `each(...)`,
and a guideline; and a bool is read by no other expectation and no expression.
*Rejected:* comparisons in expressions,
`is_true(worst(cycles.cycles.decision == sign(cycles.cycles.input_difference)))`
(a boolean type in the quantity crate's expressions and its checker, for one
predicate); the condition a number, 1 or 0, held by
`at_least(worst(cycles.cycles.decided), 1, ...)` (its records numeric where the
Python's were functional, which the comparators' ports would list as moved).

**A statistic reads one figure of its population, `sigma(offsets.offset)`, or an
expression of its figures, `sigma(dividers.voltages["out"] / condition().vdd)`:
each sample's or case's value, the expression evaluated of that sample's figures
and of the names that its test reads, typed as any expression, and the statistic
of those values, as a Python spec's comprehension computes its samples' values
before `sigma` takes them.** The voltage divider's spread is of its ratio, its
output's voltage over the supply, which its Python bench gave each sample, where
OperatingPoint gives the voltage alone. An argument reads one population of the
statistic's kind and no other measure of its test, at least one figure of it, no
statistic, and is a quantity, as a statistic's samples are; each refusal stands
at its name. A Monte Carlo statistic reads a derived value of each sample of its
population as it reads the population's figures ("A statistic reads a derived
value of each sample, ..."). The statistic of the voltages divided by the supply
after it would be another double, as a standard deviation's arithmetic doesn't
commute with a division. *Rejected:* a statistic of a figure alone and the
arithmetic after it (other figures, in their last bits); a comprehension's
syntax, `sigma(d.voltages["out"] / condition().vdd for d in dividers)` (a name
bound inside an expression, which the format's names don't have); a figure that
a custom type gives (a type for a division, against the proposal's
OperatingPoint and expressions).

**An axis of the block's own is `sweep("iin", q("5e-6 A"), q("20e-6 A"))` among
a product of conditions, as conditions.py's `sweep` is, its values quantities
written in place, of one dimension; every expression, a bench's and a spec's,
reads its value at a condition as `condition()["iin"]`, the condition's word
with the axis's name as a key, in the unit that its sweep states; a bench reads
it where a measurement depends on it, in an instance, its fixture's parameters'
values or its fixture's elements; and the checker holds every read to a
condition that has the axis: a test that measures such an instance, or whose
expectation reads it, sweeps it, and no DC state or activity reads one.** The
current mirror's ratio is measured at 5 and 20 uA of input, an axis of its own
beside the corners and temperatures, which its Python spec swept,
`sweep("iin", Quantity(value=5e-06, unit="A"), ...)`, and read,
`condition["iin"]`, to bias its testbench and to divide the output's current by.
The spec of data writes the Python's names (proposals/done/measurements.md, the
user's decision 11): the word `sweep` among a product's axes, alone, with the
condition's or in a formula of conditions; its first argument the axis's name, a
string, as a map's key is, named as a test is and none of the condition's own,
conditions.py's reserved names, the fields that `condition()` reads, `vdd` and
`temperature`, and `supply`, which a reduction over conditions names beside
`corner`, `passive_corner` and `temperature` (`names::CONDITION_OWN`); its
values `q("...")` each, as Python's `sweep` takes quantities, a fraction or an
index in `1`, `q("0.5 1")`, `q("-1 1")`, each kept as written, in its unit,
which a report records it in, so the mirror's are recorded as its Python's were,
`iin=5e-06 A`; a number, a name or a computed value is refused at it, as an
axis's other values are numbers written in place. The model holds it as an
`Axis` of kind `Sweep`, its name and its values' expressions, which the printer
writes as they read, and the structure's rules hold a GUI's model to as the
reader holds a file. The subscript keeps a block's axes apart from the
condition's own fields, `condition().vdd`, `.temperature`, `.supply_scale`, as
Python's `condition[name]` keeps them apart from its attributes: a key of the
condition's word is an axis's, which no field is. A bench is shared by its
spec's tests, and an axis is of some tests' conditions alone: the mirror's ratio
test sweeps its input, its current test measures it at 20 uA, its mismatch test
and its DC state at 10 uA. So each is an instance of the bench, as the
proposal's decision 7 makes every variant one, `swept_input`, of the fixture
given `input_current = condition()["iin"]`, `highest_input` and `typical_input`,
given `q("20e-6 A")` and `q("10e-6 A")`: the bench's expressions see the
condition and its axes as they see `condition().vdd`, and a test names the
instance that measures at its conditions. The checker knows what each reads of
the axes, each fixture's elements' values, each instance's fixture's parameters'
values and arguments and its fixture's, each expectation and each formula,
directly or through the formulas that it reads, and types each read in the unit
of the spec's first sweep of the name, so that a bench, which a spec's check
reads whole, types with its spec, and then again at each other combination of
its axes' units and of its tables' cases ("A table of cases chosen by an axis of
the block's own is a formula, ..."), at most 16 (`MOST_UNIT_CHOICES`), the bench
and the spec typed whole at each, so that a read through a formula is too: two
linear units of one dimension type alike but where an operation takes one past
the bounds of a unit's expression, as `(yV/V)^20` is past its powers of ten
where `(V/V)^20` isn't, which a diagnostic of a later typing names, where the
first found nothing at its place. That typing holds at every condition, where
the runner reads each value in its own unit, because every unit of every sweep
of the name across the spec is of one dimension and of one kind with every
other, pairwise, linear, a level, a slope or an absolute temperature
(`quantity::kind`): each two, as `dB`, which converts to no linear unit, sweeps
beside `dB` alone; and of one kind, as `dBm` and `W`, of one dimension, don't
type alike, `dBm` times a gain in dB being a level where `W` times one means
nothing. An axis swept in `dB` is read in `dB`, a value in dB as any other is,
which composes as one ("Arithmetic on quantities follows its operands' kinds,
..."), by the decibels and ratios proposal's step 4; before it, `dB` converted
to both `V/V` and `W/W`, which aren't of one dimension, so that a read of an
axis of `dB` alone had none to be typed in and was refused. The checker refuses,
in words, each at the read but where that is in the other file: a sweep of a
unit of another dimension or kind than an earlier one of its name, at its name;
a read of a name that no test sweeps; a test whose measure's instance reads an
axis that its conditions don't sweep, at the measure, naming where the bench
reads it; an expectation that reads one, itself or through a formula; an axis
swept twice in one test's conditions, of which a condition has one value; and
every read by a DC state or an activity, of its fixture's, its parameters'
values or its times, as a check builds them at conditions of its own, the
nominal one or its use's, which sweep none, the runner's scope refusing it too,
in words, where a hook's file reaches a check without the checker. The runner
resolves a sweep as conditions.py's `resolve`: each value with every later
axis's, the values of a condition sorted by name, two conditions one where their
values are, in one unit; a report's condition records them, `swept`, as
conditions.py's `proto`, and a type's call crosses with them, as
`condition_proto`; and an expression reads one at its call's condition, each a
quantity, as `condition[name]` gives one, which the runner's tests hold
(`a_block_s_own_axis_resolves_as_conditions_py_s_sweep_in_its_place` in
ledare/spec/runner/tests.rs), and the current mirror's reports record. For an
axis whose points each assign several correlated quantities written in place,
see "An axis whose points set several values at once is `points(...)`, ..."
below. *Rejected:* the axis read in the spec alone, an instance's free parameter
that a test fills in, `bench().ratio(input = condition()["iin"])` (the
proposal's decision 7 rejects it: a measurement's parameters between bench and
spec); the axis as a word, or a field of the condition's, `iin()` or
`condition().iin` (a name that a block chooses would stand where the format's
words and the condition's fields do, which a field added later would break); a
bench's own declaration of its axes and their dimensions,
`bench(axes = {"iin": "A"}, ...)` (the spec's sweep states them already, and two
statements could disagree); a read checked only as the runner plans (a test that
doesn't sweep its instance's axis would fail its check's planning, one condition
at a time, after the checker passed it); a hook given an axis's value (a check
builds its hooks at its own conditions, which it computes of a use, not of a
spec's tests); a sweep's values held to one unit (the checker types a read in a
dimension, as it types every name, and the runner in the unit of each
condition's value, as Python's `condition[name]` gives each in its own); every
sweep's units held to its first's dimension alone, as they were (an axis swept
in `dBm` and then in `dBm` and `1 W` typed every read in `dBm`, so that
`x * q("3 dB")`, a level's product, passed the checker where the runner refuses
it at `1 W`); a read of a mixed axis typed in its concrete unit, `W` of `dBm`
and `W` (the runner reads `dBm` at that unit's conditions, where a read that `W`
types, as one times `W`, means nothing); a read of an axis of `dB` alone
refused, as before step 4 (a value in dB composes as one, and converts to
nothing that a read could choose).

**A test's conditions, and a formula's of conditions, are a sum of products of
axes,
`corners("tt") * temperatures(-40, 27, 125) + corners("ff", "fs") * temperatures(-40)`,
as conditions.py's `+` joins two sets: each product's conditions after those of
the products before it, the cap applied and the conditions that it makes one
made one across the whole sum, as `resolve` does; and a product that names a
formula of a sum multiplies it as one factor, each of its conditions before the
sum with each of the sum's, in their order, as conditions.py's `*` does.** The
mirror bank's matching samples tt at three temperatures and ff and fs at -40 C,
its Python's `_MATCHING_CONDITIONS`, a union that no product writes; it is built
at that first need. The reader takes `+` of products at the top of a test's
`conditions` and of a formula of conditions, and refuses a sum written inside a
product, `a * (b + c)`, whose model would need a factor of another kind: bound
to a formula, `x = b + c`, and multiplied by its name, it means the same. The
model holds the first product as it did and the products that the sum adds after
it, each of axes alone (`Test.added`, `Conditions.added`); the printer writes
`+` between the products, broken before a `+` where a line doesn't hold them;
and the structure refuses an added product that is empty or adds its own, and a
sum whose first product is empty. A formula of a sum expands to a factor of its
own wherever a product names it (`Expanded`, `Factor::Sum`), which the runner
expands in conditions.py's order, so that `supplies(0.9, 1.0) * matching` is,
for each supply, matching's conditions in their order, and
`matching * supplies(0.9, 1.0)` each of matching's with each supply; a formula
of one product stands as its axes, as it did. The checker holds an axis of the
block's own to every condition: a test sweeps it where each of its products that
reads it does, a table has a case of each value that it takes at a condition of
any of them that reaches the table, and a condition that would sweep it twice,
in two factors of a product, is refused at the second sweep; the count of axes
is the whole sum's (`MOST_AXES`). Of a reduction over the test's conditions
(proposals/done/spec_reductions.md, step 5), a sum's conditions have each of the
condition's own axes that any product states, the others' at its nominal value,
and each of the block's that every product sweeps; one that only some sweep
leaves the test no reduction over conditions, and its resolved conditions hold
each point once ("A reduction over a test's conditions is `greatest(...)`,
..."). *Rejected:* splitting the Python test in two, tt's and the fast corners'
(the port would rename records, the reports' tests and their tables); widening
the matching to a product,
`corners("tt", "ff", "fs") * temperatures(-40, 27, 125)` (400 more Monte Carlo
samples a check); a sum at a test's conditions alone (a formula of conditions is
a value of the same kind, which refusing a sum would make an arbitrary edge, and
a formula's sum costs one factor of a second kind).

**A table of cases chosen by an axis of the block's own is a formula,
`outp_level = {0: lowest, 1: middle, 2: highest}[condition()["output_case"]]`,
Stick's table (docs/stick_format.md, "Tables"), at the top of a bench or a spec:
its key an axis swept with `sweep(...)` in `1`, read alone, never a column of
`points(...)`; its keys number literals, read by the axis's value in `1` at the
condition, each once, a case of each value that the axis takes at the conditions
that reach the table, with no default, and maybe cases of other values, which no
such condition reads; its values expressions all numbers or all quantities, each
two of one dimension and one kind.** The current DAC's transfer test sweeps an
index in `1`, `output_case`, that chooses among cases its Python spec listed,
`_OUTPUT_CASES[int(value_in(condition["output_case"], "1"))]`, the receiver's
levels of each output, which are computed formulas of `r()` and
`condition().vdd` (its `transition` codes, which are written in place, moved to
`points(...)`, below). Stick's table chooses by a key with fixed values, `pdk()`
or an enum's, and refuses an `Int` key, which has no list of values to cover; an
axis's values are listed, in each test's sweep, so the checker holds a table to
them where a test reads it, through a formula, a bench's instance that the test
measures, or an expectation, refusing a swept value that it has no case of, as
Stick refuses a table that leaves a value out, where the test reads it or at the
measure whose instance does, naming the table, its axis, the test and each such
value. Stick also refuses a table that names a value that the key can't take,
and this one doesn't refuse a case of a value that a test doesn't sweep its axis
to, which that test doesn't read (the user's decision of 2026-12-08): a Stick
key's values are its type's, the same at every read of the table, so that a
value outside them is a mistake wherever it is; an axis's are each test's own,
and a block states its table once, as a code's bit,
`bit2 = {0: 0, 1: 0, ..., 7: 1}[condition()["code"]]`, for tests that each reach
some of it, at its top code alone or a probe at four of its eight codes. A case
that no condition of a test reaches isn't read by that test, which is refused
neither for leaving a value of the case unswept nor for what the case reads
(below); its unit is still typed with the table's. The key is a number, not a
quantity, `{0: ...}`, not `{q("0 1"): ...}`: an axis in `1` reads its value as
one, as `condition()["output_case"]`, a quantity in `1`, gives the value of its
sweep's `q("0 1")`; and whole numbers print without a point, `0`, as the file
writes them. An axis's value is read as a whole number nowhere else: the format
has no `int(...)`, and a table's key is its only index. The model holds a table
as a formula's `Table`, its key's expression and its cases, each a key and its
value's expression (format.proto); the structure refuses a table of no case and
a key twice in a model, as the reader does in a file; the checker types it by
its first case's unit, refusing a key that isn't an axis swept in `1` read
alone, a number beside a quantity, and each two cases of two dimensions or of
one dimension and two kinds, a level beside a linear value, as an axis's units
are refused (`unlike`), so that a use typed in the table's unit means what it
does at every case: `dB`, which converts to no linear unit, is of no linear
unit's dimension, and so beside `dB` alone; and then types every use of it again
at each other case's unit, as it types an axis's reads at each of its units, in
the same combinations, within `MOST_UNIT_CHOICES` with them, so that a use that
one case's unit takes past a unit's bounds, `chosen ** 20` of a case in `yV`, is
refused, naming the case: the tables over one axis at their cases of one key
together, as one condition chooses each one's, a key that types every table as
an earlier one does that earlier one, and a case that reads a table or an axis
swept in several units a choice of its own, so that a table over another table's
cases types at each of theirs, and every case's unit is typed, whether or not a
test reaches it; and the runner evaluates the key, then the case that it
chooses, and no other, at each condition, refusing a value that it has no case
of (formulas.rs, `Values`). What a case reads is held to the conditions that
reach it alone, as the runner reads it there alone: a read in a case stands
where the table's axis is the case's key (`Guard`), so that a test sweeps an
axis that a case reads where each product of its conditions that sweeps the
table's axis to the case's key does, and a table that a case reads has a case of
each value that its axis takes at those products' conditions that choose the
case, so that a table in case 1 of a table over `mode` that reads `mode` itself
needs a case of 1 alone where a test sweeps `mode` to 0 and 1; the checker tells
it of each product factor by factor, as a condition of a product is one of each
factor's, never expanding a sum within a product. A read's guards hold each axis
once, to the keys that all of its cases allow, and a read whose guards allow no
key of an axis, as in case 0 of a table over `mode` within case 1 of another, is
left out, as it is read at no condition. A formula keeps a read under each set
of guards that it needs: of two sets of one read, one that allows every
condition that the other allows is kept alone, two that differ in one axis's
keys alone are joined, with those keys together, and the rest are kept, each
checked on its own (`tidied`), as a read in the cases of `(mode, profile)` at
`(0, 0)` and at `(1, 1)` keeps both, whose join would allow `(0, 1)` and
`(1, 0)` too. So a chain of tables over one axis, each choosing between two
formulas of the one before it, keeps each read once, not once for each of the
chain's paths through their cases, which made a chain of 16 such tables take
over 30 s to check. A calibration's bias,
`bias = {0: q("100 mV"), 1: condition()["trim"]}[condition()["mode"]]`, asks
`trim` of the conditions that sweep `mode` to 1 alone, so that a test of the
normal mode, or a product of a sum that sweeps `mode` to 0, sweeps no `trim`
that it would never read. A case's unit is typed all the same, whether or not a
test reaches it: each use of the table is typed at its unit, as a read of an
axis is at a unit that another test alone sweeps it in. A table means the same
at each use, its cases typed where they are written, whichever tests reach them:
as its cases are of one dimension and one kind, a typing at a case that a test
doesn't reach refuses only what that case's unit takes past a unit's bounds,
which stating the case in another unit mends; and the checker types the bench
and the spec whole at each choice of units and cases, never one test apart, as
typing a test at the cases that it reaches alone would. *Rejected:* a table of
tuples, as Python's `_OUTPUT_CASES` of three values a case (a formula is one
value, so each of its values is a table of its own over one axis); a table of
fixtures or instances, a measure chosen by the condition (a larger form, a
measure planned per condition, which the current DAC needs none of once its
Python split the case that its receiver's resistance changes into a test of its
own); an `int(...)` of an axis (an index is a table's key, and an axis's value
stays a quantity elsewhere); a default case (Stick has none, so that a value
added to a sweep is refused at each table over it until the table gives it its
case); a quantity key, `q("0 1")` (a key is matched to the axis's value in `1`,
which a number states); keys exactly the values to which each test that reads
the table sweeps the axis, as they were until the user's decision of 2026-12-08
(no test could read some of a table's cases, a test at a block's top code alone
or a probe at four of its eight, whose workarounds, three axes of 0 and 1 and
sums of their products, or `points(...)` repeating the code's bits in each test,
were long and copied the block's mapping, for a refusal of a case that a test
doesn't reach, which is no fault of the test's: a mistyped key is still refused
where a test sweeps the value that it meant); an opt-out on a table, as
`partial = True` (a switch that changes what a table means, which a reader of
each use would look up at the table); a warning of a case that a test doesn't
reach (it is no fault, and a diagnostic of the checker refuses); keys held to
the values to which any test of the spec sweeps the axis (whether a test's read
of a table is refused would depend on the spec's other tests, and removing a
test could refuse a table that it alone reached); a table read at some of its
cases refused for `points(...)` written in its place (each test that reads it
would copy the block's mapping); what every case reads held to each test that
reads the table (a test of a normal mode would sweep a calibration's trim, which
it never reads, and a table in a case that it never reaches would be held to its
sweep); a use typed at the cases that its test reaches alone (as above).

**An axis whose points set several values at once is
`points("<name>", columns = [...], rows = [[...], ...])` among a product of
conditions, assigning one written quantity per column in each row, recorded as
its columns in `Condition.swept`, and a column of `points(...)` does not choose
a table of cases.** Correlated stimuli such as a transition's `(before, after)`
codes or a comparator's gain code and common mode would otherwise scatter across
separate index-keyed tables and record only a synthetic index in reports. With
`points(...)`, each row keeps a point's values together, expressions read each
column as `condition()["<column>"]` by the same path as a `sweep(...)` (so a
column in `1` binds to an integer parameter directly, as the current DAC's
`before` and `after` bind to `CodeTransition`'s `int32` fields), and reports
record every column in `Condition.swept` with no change to `Report`. The model
holds `Points` as a member of `Axis.kind` (`name`, `columns`, `rows` of
`PointRow`, each with `values` and `place`), and `AXES` includes `"points"` so
formulas of conditions and sums of products handle it without new kinds. The
reader and `structure.rs` alike require a valid axis name, at least one distinct
valid column name, at least one row, one written quantity (`q(...)`) per column
in every row, and no `doc`. The checker enforces that an axis name is never both
a `sweep` and a `points` table in one spec, every `points` table of one axis
name has the same columns in the same order, no column shares a `points` axis's
name, reading a `points` axis name itself is refused (naming its columns), every
column's values are pairwise of one dimension and one kind across rows, tables
and any `sweep` of that name (typing reads across every column unit through
`Choice` just as `sweep` does), and no product assigns a name twice across any
combination of `sweep` and `points`. The runner adds `Assigned::Point` to
`runner/conditions.rs`, inserting every column of the chosen row into the
resolved condition's sorted `swept` map, and `ledare/view/spec/fill.rs` formats
the axis by its kind. A column of `points(...)` is refused as the key of a table
of cases, both at the table's key when the name is only a `points` column and at
the test when a name is swept in one test and a `points` column in another,
where a condition that assigns the column reaches the table, as a read in a
table's case is held to the conditions that reach the case alone: a column is
read and is not an axis (whereas a table chooses by an axis swept with
`sweep(...)`), `points(...)` exists specifically to write correlated values in
rows instead of indexing tables, and keying a table on a column would complicate
`Choice`'s 1-to-1 unit correlation with sibling columns; refusing it is simple,
safe and reversible if a block ever needs it. The current DAC's
`code_transition` test adopts
`points("transition", columns = ["before", "after"], ...)`, dropping its
`before` and `after` tables while keeping `output_case` as tables because its
levels are computed formulas of `r()` and `condition().vdd`. *Rejected:*
allowing a `points` column to key a table of cases (reintroduces table
indirection on top of `points` and complicates `Choice` correlation with no
block needing it); allowing formulas or computed expressions inside `points`
rows (written-in-place quantities match `sweep(...)` and keep condition
resolution independent of expression evaluation, while computed cases stay
tables); allowing a `points` axis to share a name with one of its columns or
with a `sweep` (ambiguous between the axis and the read value, especially once
reductions name axes); adding a new `points` field to `Report`'s `Condition`
(recording each column in `Condition.swept` keeps report readers and `data_run`
unchanged).

**A source's waveform in a transient that its bench fixes is its fixture's,
`vsource(dc, ac = ..., transient = pulse(initial, pulsed, delay = ..., rise = ..., fall = ..., width = ..., period = ...))`
or `transient = piecewise_linear([(time, value), ...])`, as parts.py's `vsource`
states one of its `pulse` or of (time, value) points: its levels and values in
its source's unit and its times in s, each written; the model holds it as a
member of `Source`'s oneof `transient`, as circuit.proto's `SourceValue` holds a
source's, and the runner writes each figure into its field of `Pulse` or of a
`PiecewiseLinear`'s points, so that a testbench is the Python bench's to the
byte, and refuses, where it builds the fixture, a rise, a fall, a width or a
period that isn't more than 0, which ngspice would replace; a stimulus that a
type's parameters or its search choose is the type's, which it drives through
its fixture's sources' drives.** The power switch's gate cycle drives its gate
from ground to the supply and back in its transient, the first port with a
time-varying source, which the proposal's decision 11 builds there. The waveform
is the fixture's because its bench fixes it, as it fixes a DC value, and no
type's parameter or search chooses it; because every instance on the fixture
simulates it, so that two types that read one cycle, as the inverter's energy
and its delay will, share its simulation without stating the drive twice; and
because an activity is a fixture that the checks simulate without any type, as
the logic blocks' input cycling and the comparators' clocks are, so a fixture
must hold a waveform in any case. The proposal's decision 1, a stimulus is the
type's, stays for the stimuli that a type's parameters or its search choose, the
comparators' scans and the current DAC's codes, which a type drives through
`drive(...)` ("A simulation drives its fixture's sources otherwise than the
fixture only by its drives, ..."). The checker types each level in its source's
dimension and each time in s, and the pulse's expressions are read where a
source's are, for the formulas and the axes that they read, which the hooks'
file keeps (`source_values`, ledare/spec/format/transient.rs, which states a
source's expressions once). An activity on a pulsed fixture is parts.py's
testbench to the byte at two conditions (`//ledare/spec:data_spec_test`), and
the power switch's comparison held its gate's energy to its Python's until its
switch (proposals/done/measurements.md, step 6). Every time is written,
`q("0 s")` too: parts.py's `pulse` defaults each to 0, which ngspice reads as a
default of its own, its time step for an edge and its stop for a width or a
period, so a time left out would be a choice made unseen. The same defaults are
why a pulse's times are checked where its fixture is built, at its condition,
once its formulas are evaluated (`pulse_times_hold`,
ledare/spec/runner/testbench.rs): ngspice replaces a rise or a fall that isn't
more than 0 with its time step, a period that isn't with its stop, and a
negative width with its stop, each a waveform other than the bench's, without a
word, so the runner refuses each, and a width of 0 too, a pulse that never holds
its pulsed level, naming the bench, the fixture and the element; the check, or
the hook, that builds the fixture fails. The checker types the times but can't
know their values, which formulas of the requirements and the condition give, as
the buck stage's low side's width, `low - edge`, which a duty cycle that leaves
its gate less than an edge makes negative, where ngspice would hold the low side
on into the next period's high side, and which its Python bench refused
(`timing`); its activity builds the same fixture. The delay ngspice takes as it
is, negative too. The folded cascode's and the Miller OTA's settling steps,
piecewise linear in their Python benches' `step_testbench`, are their type's,
SwitchedCapacitorStep's, which drives the stage's plate: the step's size and its
times are the type's parameters' and its reading's, which reads each step's
settling from when the plate moves and its settled level at the next phase's
start, so that a fixture's waveform would state the times again, beside the
type's, with nothing to hold them alike; their slewing activities' stepping is a
pulse, the fixture's, as an activity has no type (folded_cascode.bench's and
miller_ota.bench's `stepping`). A piecewise linear waveform that a bench fixes,
as the comparators' activities' inputs are, held at their cycles' difference by
points of one value, is the oneof's next member,
`transient = piecewise_linear([(time, value), ...])`, built at the StrongARM's
port (the user's decision of 2026-11-20), rather than its Python's activities
changed to DC sources, which would step their transients without the waveform's
breakpoints and move their figures: its points a list of one pair or more, each
in parentheses, of a time and a value, which the printer writes a point to a
line where they don't fit on one; its times, as they evaluate, checked in the
runner's `problems` as validate.py checks a `PiecewiseLinear`'s, sorted, two at
one time a step, and none missing, in its words; and its netlist parts.py's of
(time, value) points, to the byte at two conditions
(`//ledare/spec:data_spec_test`). *Rejected:* the pulse the type's,
EnergyPerCycle driving its source (the inverter's energy is its supply's, not
its input source's, so the type would drive one source and read another, its
delay, of another type on the same cycle, would drive it again, which nothing
holds alike, and no activity has a type); a word of its own, `vpulse(...)` (a
source's kind is its element, and the oneof keeps one element with its DC and AC
values, as SourceValue does); the times by position, as SPICE writes them (seven
figures that read only by their order); times defaulting to 0 (above); the word
`pwl`, SPICE's (an abbreviation that reads only to those who know SPICE, where
the bench language's other words are whole, as `pulse` and `common_mode` are;
the user's decision of 2026-12-10); a piecewise linear waveform's times and
values as two lists (two lists that pair only by their positions, which nothing
holds alike); the times' check in a type that reads the fixture (a type knows no
pulse's times but those its parameters state, and an activity, which ngspice
simulates too, has no type); a width of 0 taken, as ngspice takes it (a pulse
whose edges meet, which no bench means, and which the buck stage's Python bench
refused).

**A logic block's driver is an element of its fixture,
`driver(dut(), at = (x, y))`, a chain of `COPIES` copies of the block under
test, the logic gate whose ports it has, an inverter's `a`, `y`, `vdd` and
`vss`, the first copy's input and the last one's output; the runner builds the
chain as a module of its own, `logic_driver_<hash>`, as `Netlist.build` builds
one, which the fixture places once; and the count is the framework's, four.**
The inverter's and the buffer's activities drive their input from copies of the
gate that it drives ("A logic block's activity drives its input from gates,
..."), which their Python benches placed as one module, `XDRIVER`, so that the
testbench places the block's module once, as the electromigration and voltage
checks require. That chain is the framework's already, by that decision, so the
format states it in a word of its own, built at the inverter's port: the
runner's testbench builder makes the chain (ledare/spec/runner, `testbench`), a
spec of data's hooks place the block at each copy, as at the block under test
(`data_spec._placed`), and an activity of a driven inverter is the testbench
that `Netlist.build` draws to the byte (`//ledare/spec:data_spec_test`). The
checker refuses a driver of a block whose ports aren't a logic gate's interface,
its inputs, `y` an output, `vdd` a supply and `vss` a ground ("A driver of a
gate of several inputs names the input that its copies chain, ..."), by their
directions and roles, which the runner's schema carries of the block's circuit
(`Schema::with_port_kinds`), as a gate of those names whose `a` is its output
would chain backwards; and the runner's builder refuses the same. A driver's
gate may be a child of the block under test, by its instance's name,
`driver(dut(), child = part("X1"), at = (x, y))` ("A driver names its gate's
child as `child`, ..."), as the buffer's chains its first stage, built at the
buffer's port: the checker refuses a child that the block doesn't place, and
holds one to a logic gate's interface, where the schema carries the block's
children with their ports (`Schema::with_children`), as the runner's does of the
block's circuit, but of an extracted block, whose SPICE text names no children
and whose activities are its schematic's; the runner chains the child's module,
refusing a child that the block doesn't place; and a spec of data's hooks place
the child at each copy by its module, the first by its name of children of one
module, which are one circuit, as a sweep's variant of the buffer whose stages
are alike makes them. A fixture connects the driver's ports (its gate's, an
inverter's `a`, `y`, `vdd`, `vss`) to nets with `wires` and `labels`, so the
bench's source drives the chain's input on the net `insource`, which the Python
benches named `in_source` until the inverter's port. *Rejected:* a bench's own
module, `block(ports = ..., elements = {...}, wires = [...], labels = [...])`,
its copies placed (more general, but larger: ports and their roles, its own
checks, naming and nesting, which no block needs before fixtures that a program
generates, the proposal's later form of the user's decision 1); several `dut()`s
at a fixture's top (the checks refuse a testbench that places the block's module
more than once, `dut()` can't name a child, and the requests would not be the
Python's); the count a keyword (four is the decision's rule, not each fixture's
choice); leaving the logic blocks in Python until fixtures that a program
generates (no other reason keeps them there).

**A driver of a gate of several inputs names the input that its copies chain,
`driver(dut(), input = "a")`, and its ports are its gate's, so that the fixture
holds each copy's other inputs as it holds the block's, on one net; a gate of
one input names none, and its chain is the module that it was (decided by the
user, 2026-12-05).** A NAND2's or a NOR2's activity cycles one input and holds
the others, as a downstream library of logic cells found when the driver refused
every gate whose ports weren't an inverter's: its cells' activities took a
source's ramp of 100 ps in the driver's place, the stimulus that "A logic
block's activity drives its input from gates, ..." rejects. Each copy held so is
the gate in its activity's state, a fanout of one through the input that the
activity cycles, so that decision's rule holds unchanged: the block's own code
or its child's, no dependency, four copies, whose even number keeps the input's
sense whatever the gate. The chain's module has the gate's ports, its inputs in
their order, then `y`, `vdd` and `vss` (`spec_format::driver_ports`): the
chained input the first copy's, `y` the last one's, and each other input every
copy's, on the chain's port of its name. So the fixture states where an input is
held once, for the block and for the copies that drive it, a wire or a label as
any port's, `wire(net("held"), [term("VHELD.p"), port("XDRIVER.b")])` and
`label(net("held"), at = port("DUT.b"))`, on a source or a rail; a copies' input
left open is a port on no net, which the fixture's check refuses, as the block's
would be; and `XDRIVER.b` is the copies' `b`, where ports of the driver's own,
`a` and `y` whatever the gate, would have fed the source's edge at `a` into the
copies' `b`. The checker and the runner hold a driver alike
(`spec_format::chained_input`): a gate's ports are an output `y`, a supply
`vdd`, a ground `vss` and inputs, every other port, each by its direction and
role where the schema carries them; the named input is one of them; and a gate
of several that names none is refused with what to write, `input = "a"`. A gate
of one input may name it, to the same chain. An inverter's chain has the ports,
the nets and the instances that it had, byte for byte, so its module's name and
its testbench are unchanged (runner_test,
`an_inverters_chain_is_the_module_that_it_was`; `//ledare/spec:data_spec_test`).
A fixture's picture draws the driver as a triangle of its gate's inputs ("A
fixture's picture uses `.schi`'s grid, ..."). In the fixture's connectivity and
the hooks' stripping of its geometry, where the caller has no circuit of the
gate, the spec's hooks, or the checker of a child whose ports its schema lacks,
or the gate's ports aren't a gate's, which the driver's own check refuses, the
driver's ports are those that the fixture's wires and labels name of it
(`element_connections`), so that one fault is one message; a picture, which
draws the gate's ports, holds the gate as the checker and the runner do, by its
ports' directions and roles where its circuit states them (`chained_input`), and
refuses what they refuse rather than draw it. The runner builds each driver's
chain before it resolves the fixture's nets, so that a gate of several inputs
that names none is refused with what to write there too, rather than as the
ports that the fixture leaves open; and it names the nets between the copies
apart from the gate's ports as SPICE reads them, whatever their case.
`//ledare/tests/gate_driver_test` simulates a NAND2 driven through each input,
which times its delays only where the chain passes the source's edge; measured
on the downstream NAND2 and NOR2 on gf180mcuD, at their worst corners (a probe,
outside git): the NAND2's output forward-biases its PMOS's drain junction by
0.197 V from the bench's 20 ps edges, 0.096 V from the 100 ps ramp and 0.069 V
from four copies, against a figure of 0.1 V; the NOR2's series node by 0.57 V,
0.24 V and 0.15 V; and the copies kick the block's own input past the supply, by
0.10 V and 0.19 V, which an ideal source, a ramp's too, holds at the rails. A
gate whose output no one input drives combinationally, a flip-flop's clock, has
no chain of its copies; its activity keeps the bench's edges until a decision
says what drives it. *Rejected:* the held inputs as the driver's keywords,
`high = ["b"]` and `low = ["b"]`, on the chain's own rails, its ports `a`, `y`,
`vdd` and `vss` whatever the gate, as this change first had it (where an input
is held would be written twice, a keyword for the copies and a wire for the
block, which nothing holds alike; the chained input would be the one left
unnamed; and the port `a` would feed whichever input that is);
`held = {"b": "vdd"}` (the same, and a dict of strings that name ports as
values); the levels inferred from the gate (no port states which level enables
it); the gate's output and rails found by their ports' kinds, of any name (a
second rule beside the names', for a schema that carries no kinds; no gate here
names them otherwise); the driver drawn as its gate's own symbol (a child's
symbol isn't the fixture's to draw, and an inverter's picture would change);
another block as a driver, the library's inverter (each of the block's actions
would depend on that block's code, as for the comparators' clocks in "A logic
block's activity drives its input from gates, ..."); a ramp on the ideal source
(rejected there, a figure of the bench's that still holds its node at the
rails).

**A driver names its gate's child as `child`,
`driver(dut(), child = part("X1"))`, and `dut()` names the block under test
alone and takes no argument, which the reader refuses with what to write,
`dut("X1")` the driver's former spelling (decided by the user, 2026-12-06).**
`dut()` placed the block under test, but in a driver's gate `dut("X1")` named a
child of it, a form that no element could take: the reader carried a refusal of
`"DUT": dut("X1")`, and the checker another of the model edited as a proto,
because the one word read two ways. As a keyword the child stands beside
`input`, `driver(dut(), child = part("X1"), input = "a")`, an AND2 of a NAND2
and an inverter chaining its first stage's copies; the model holds it on the
driver, `Driver.child`, a reference with its place, so that a child that the
block doesn't place is refused there, and an empty one too, by the reader, the
checker and a picture there, and by the runner, whose errors name the file, the
fixture and the element, alike (`spec_format::driver_child`), which would
otherwise read as the block itself and chain its copies in the child's place;
`dut(1)` is refused as an argument, with no child's name to suggest; and `Dut`
holds nothing, its field 1 reserved, so that no model states a child where no
driver reads one. `driver(dut())`, every driver of the block itself, the
inverter's and the downstream library's, reads as it did; the buffer's bench and
the runner's fixture of a child, `//ledare/tests/data_spec_test`, are the two
that chained a child, and their chains and testbenches are unchanged, as the
model reaches them the same. *Rejected:* `driver(child = part("X1"))`,
`driver()` the block itself (a driver of nothing written reads as one of no
gate, and every bench with a driver would change); keeping `dut("X1")` (the
word's two readings and their two refusals); the child on `Dut`, written as a
keyword there, `dut(child = part("X1"))` (still a form of `dut` that only a
driver may take).

**A source states its AC drive's phase as `ac_phase`, an angle, beside its
magnitude, `ac`, which the runner gives circuit.proto's `ac_phase_degrees` in
degrees, and which stands only beside an `ac`.** The preamplifiers drive their
inputs differentially, VINN at 0.5 V and 180 degrees, as their Python benches'
`parts.vsource(..., ac_phase_degrees=180)`, so that a fixture of data states it
and its requests are the Python's; written in the unit in which the Python
states it, `q("180 deg")`, it converts exactly. *Rejected:* a negative AC
magnitude (another line of the netlist, `AC -0.5` against `AC 0.5 180`, whose
request isn't the Python's); the phase given by a type's drive (a fixture's AC
excitation is what it is, which every instance on it and its DC states share, as
its DC values are); the phase in degrees as a number (a figure of a dimension is
a quantity).

**A fixture's switch and controlled sources are elements,
`switch(on = ..., off = ..., threshold = ..., width = ...)`, `vcvs(gain)` and
`vccs(transconductance)`, circuit.proto's `Switch`, `Vcvs` and `Vccs`: the
switch's four values by keyword, each written, and a controlled source's one by
position, as a passive's; each in its dimension, ohm, V, V/V and S; and a
switch's values held to the circuit's bounds where its testbench is built.** A
fixture holds a neighbour of the block that is driven for part of a transient
and left to itself for the rest, a sampler that opens, or the DAC and the
comparator of a loop around a logic block
([fixture_switches.md](../../proposals/done/fixture_switches.md), "Why" and "The
loop around a logic block"), which a resistor of two values only stood in for.
The model holds a switch as format.proto's `Switch`, of four expressions, and
both controlled sources as `Controlled`, of one, as the three passives share
`Passive`; the runner writes each figure into its field of the circuit's device,
in its unit, and holds a switch's to validate.py's bounds through validate.rs's
`switch_problems`, in its words, as it holds a passive's to its rule
(`testbench::problems`). A switch's values are keywords because they are four
figures of two dimensions that read only by their order otherwise, as a pulse's
times are keywords ("A source's waveform in a transient that its bench fixes is
its fixture's, ..."): `on` and `off` are both resistances, which a position
would swap without a word. Each is written, none defaulted: ngspice's own
default `off`, 1 TΩ, is a time constant of 2 s on 2 pF, and a default threshold
or width would be a choice of the bench made unseen (fixture_switches.md,
"Decided"); the reader refuses one left out at the call, naming the element and
each that it lacks, and the checker the same of a model edited as a proto, at
its element. The values of each kind are stated once, elements.rs's
`switch_values` and `element_values`, which the checker, the printer, the
runner, the view and the hooks' file read, so that a switch's values reach a
sign-off activity's fixture as a source's do (`hooks_spec`). The control is a
net of the fixture, never a waveform of the element's own, so a simulation still
drives independent sources alone ("A simulation drives its fixture's sources
otherwise than the fixture only by its drives, ..."). The three are drawn with
built-in symbols of their own
([schematics](schematics.md#drawn-schematics-files), "A switch's and the
controlled sources' symbols are ..."). *Rejected:* a switch's values by position
(above); defaults for any of them (above); a value message of each controlled
source's own, `Vcvs { gain }` and `Vccs { transconductance }` (one expression
each, which `Passive` already shows can be shared); `gain = ...` and
`transconductance = ...` as keywords (one value, which a passive takes by
position); a behavioural source, an expression of the fixture's node voltages
and time ("A fixture has no behavioural element, ...", below).

**A fixture's switch is its law of its control at each instant, without state,
charge, noise or mismatch: at DC and in a transient the law at that instant, at
an operating point the state that its control's value there gives, in an AC
analysis its linearisation there, in a noise analysis an element that
contributes no noise of its own, and in a Monte Carlo run the same in every
sample.** bench_format.md states this beside the element, as what a bench may
rely on of any simulator's compiler. It is the neighbour without what the real
one adds, so that a block's bench measures the block's own share, and the real
neighbour's share, its charge injection, its capacitive feedthrough and its
noise, is measured where it is placed, in the parent's bench. The linearisation
holds the control's transconductance, `v(a, b)` times the conductance's slope,
as ngspice's AC analysis of the behavioural source returns it (9.830 µS at the
middle of a band of 0.1 V with 1 V across a switch of 1 kΩ and 1 TΩ,
[fixture_switches.md](../../proposals/done/fixture_switches.md), "What"), and
the conductance from `a` to `b` that the control gives, apart. The
transconductance is 0 outside the band and where no voltage is across the
switch; the conductance is the law's wherever the control stands, so a switch
held on or off is a resistor of `on` or `off`, and one at its band's middle with
no voltage across it a resistor of their geometric mean, about 31.6 MΩ of 1 kΩ
and 1 TΩ. In a noise analysis that conductance still shapes how the other
elements' noise reaches an output. It contributes none of its own because a
behavioural source has no noise to give, and a fixture that wants its on
resistance's states it with a `resistor` in series and a small `on`, where a
noise of its own would be a second resistance that the bench doesn't write. It
has no mismatch as no ideal element has, as a `resistor` of a fixture has none.
*Rejected:* the on resistance's thermal noise (a `B` source has none, and a
series resistor states it where a fixture wants it); a state, so that the switch
has hysteresis or holds a decision (a model of one neighbour's latch, which the
parent measures with the real one); a charge, injected at its edges or coupled
from its control (the real switch's, which depends on its devices, sized in the
parent); mismatch of its values (no other ideal element has any, and a Monte
Carlo sample would move the fixture as well as the block).

**A fixture has no behavioural element, an expression of its node voltages or of
time: a neighbour that switches or decides is drawn of `switch`, `vcvs` and
`vccs`, or stood in for by a resistor at two values or a type that drives the
decisions, and one that none of these draws is measured in the parent.** A
behavioural source, as ngspice's `B`, would put one simulator's expression
language inside a bench, or add node voltages and time to the bench's typed
expressions; a discontinuous expression would be the bench author's convergence
problem; and a wrong model of a neighbour would be an error inside a spec that
no check reads. The three elements draw both reports that asked for one: a
sampler that opens, and the loop around a SAR logic block, whose DAC is `vcvs`
in series and whose comparator is two switches; the loop converted the
downstream logic's four inputs to their codes, and inputs 0.02 LSB either side
of a threshold to the codes either side (fixture_switches.md, "The loop around a
logic block" and "The SAR logic's loop"). The comparator's decision is the ideal
one only where its aperture, its settling and its level at the read hold, which
the elements don't check, so bench_format.md says what the bench states and its
measurement holds. The stand-ins stay valid. A resistor whose value is a
parameter of its fixture, at the on resistance and at a large one, is the
simpler choice where each run is of one state, or where a large resistance only
gives a node a level at DC; it simulates no moment of opening, and its open run
starts from its own operating point. A type that drives the decisions and checks
them ("A simulation drives its fixture's sources otherwise than the fixture only
by its drives, ...") states the neighbour's timing exactly, and reports a wrong
logic at its first wrong decision, where the loop reports the code that it
converts. *Rejected:* a behavioural source (above); a resistor whose value a
waveform gives (its control would be a waveform of the element's own, a second
kind of thing that a type drives, and an output of the block could not control
it); the controlled sources without the switch (they are linear: a DAC and no
comparator, and no node that is released); documenting the limit and adding
nothing (three of this repository's fixtures already stood a large resistor in
for an open switch); a bench's own module, `block(...)`, to hold the loop's 24
elements as one ("A logic block's driver is an element of its fixture, ...",
which rejects it until a program generates fixtures).

**The first fixture to hold a switch is the double tail's, adopted where no
limit of its spec moves: a figure that moves within its limit is reported beside
the resistor's, and one that moves enough to need its limit changed is explained
before the limit is.** Its `RDP` and `RDN`, 100 MΩ beside the DAC's capacitors
so that the comparator's inputs have a level at DC, become switches that a
source of its fixture opens in the first reset. Its fixture is one comparator on
two held nodes, the case of the downstream report; the change is two resistors
for two switches and a source; and three of its decks solved with the switch,
their inputs within 3 µV of the resistor's and their decision times and charges
the same to six digits (fixture_switches.md, "The double tail's decks"). The
gate is its spec's checks before and after layout, with its Monte Carlo, its
offset searches and its gradient test, and its six activities' sign-off checks,
each figure beside the resistor's, and each activity's last period shown to be
periodic with the switch ("A spec's activities are what its use sustains at
most, ..."). The adoption's results stay with the block and the proposal.
*Rejected:* the folded cascode's or the Miller OTA's `RF` first (the feedback of
a stage whose step a library type drives and times, a larger change); adopting
it in every fixture with a large resistor at once (each moves its spec's
figures, which each gate holds apart); adopting it only where no figure moves (a
shift within its limit is the switch's effect, which a gate reports, not a
failure).

**A fixture's picture uses `.schi`'s grid, wires and labels — `at`, `flip` and
`turn` on each element and `wires` and `labels` on `fixture`, without `when` or
`port(...)`.** Reusing `schematic_geometry` gives `.bench` fixtures the same
coordinate rules, track wires, pin/point labels, built-in ideal symbols, picture
checks, SVG/PNG renderers and helper tools (`bench_places`, `bench_shift`) as
`.schi` schematics
([../proposals/done/schematic_geometry.md](../../proposals/done/schematic_geometry.md)).
A fixture passes `check_nets_rule = false` (testbenches allow labeled nets that
join one connection for probing) and `ground_net = Some(ground)` (so ground
labels render with the ground symbol and refuse `side`), draws `dut()` with the
block's symbol or `default_box`, draws `driver(...)` as a triangle with its
gate's ports, its inputs down the left, named where there are several, and `y`,
`vdd` and `vss`, an inverter's 6×6 as it was (`driver_symbol`), its mark, `4×`,
a step below the middle row where an odd count of named inputs puts one there,
as two inputs' names stand a step above and below it, and writes each ideal
element's value expression as the `.bench` file writes it because one fixture
picture serves every condition. Both `check_bench` and `testbench::built`
resolve connectivity through `schematic_geometry::resolve_connectivity` without
symbols or picture checks, producing the exact same canonical testbench
`Package` bytes as the deleted ASCII path. *Rejected:* keeping legacy ASCII
`drawing` fixtures once all benches moved to geometry (two representations and
the deleted ASCII drawing parser in `spec_format` and `spec_runner`); a
bench-specific diagram syntax or separate renderer (splits rules and maintenance
from `.schi`); requiring a block symbol to simulate (Python-generated blocks
have no `.schi` symbol and rely on `default_box` for pictures only).

**The format grows by additions, each a field or a word that a port adds when it
needs it, and no port makes the two changes that would break it: reading a list
of strings as values, and keeping every expression a scalar for good.** The
inventory needs, beside what the OTA does: lists of expressions and repeated
parameter fields, for the comparators' sequences of inputs; activities whose
stimuli a type gives, as a source role that the type drives; and selection by
the condition, for the current DAC's tables of cases, which its index, an axis
of the block's own, chooses (above). A repeated role is a list of references,
and a list of values is a list of expressions, `[q("1 mV"), q("-1 mV")]`, never
a list of strings that a type reads as numbers; an `Expression` is its text,
which may come to write a list or a table as the evaluator gains them, so no
field is shaped on the premise that each is one scalar. When a word is renamed
so a later design's vocabulary reads cleanly (as `every` became `worst` in
proposals/done/spec_reductions.md, step 1), the old word is simply gone, with no
refusal of its own, by the lead's decision of 2026-12-08, as a word that the
reading test renames later would be (Deferred, "The reading test's designer
half"), while the model's and report's proto field names (`Expectation.every`,
`Measurement.every`) stay. So too a probe's path written with dots, `DUT.tail`,
which became `DUT/tail` (proposals/done/looks.md, step 1): it holds no slash, so
it gets the error that a probe without a path gets, which shows the form to
write. Reductions across a collection are a closed table (`sum`, `greatest`,
`least`, `peak_to_peak`; proposals/done/spec_reductions.md, step 3;
`greatest_to_least_ratio`, proposals/done/decibels_and_ratios.md, step 6; "A
spec reduces a figure along four kinds of axis, ...") rather than ad-hoc
per-block words, each standing as an expectation's or derived value's whole
value (step 4) and refused inside arithmetic, another reduction, a statistic, a
limit or a formula; over a test's conditions, `greatest`, `least`,
`peak_to_peak` and `greatest_to_least_ratio` take `over` and `per` (step 5), and
a spec's formula may be a list of axes' names, which those two alone read ("A
reduction over a test's conditions is `greatest(...)`, ..."). *Rejected:* a
renamed word's old one refused in words that name the new one (an arm of the
reader for each word renamed, kept for good, where the format's error of an
unknown word refuses it already).

**A look is a third kind of file of the format's, `<name>.look`, which says
which simulations of a block it reads and which columns of their waveforms: its
formulas at its top, as a spec's, and then one call, `look(queries = {...})`,
each query a call of `query(...)`, always broken, as a test is, its keywords in
their signature's order and its doc last; the crate `spec_format` reads it
(`read_look`), prints its canonical text (`print_look`), which `//:format`,
`format.check` and a project's `ledare_format` and `ledare_lint` give `.look`
files through `spec_fmt`, and checks it (`check_look`), each in modules of their
own beside the bench's and the spec's, look_read.rs, look_print.rs,
look_structure.rs and look_check.rs, each a child of its kind's module, whose
words and shapes it reads by (proposals/done/looks.md, step 3).** Nothing reads
a look: no spec, no bench and no measurement type, so a look changes no verdict,
and a spec still refuses a test with no expectations. It is the spec's format
with another root word, as the proposal's reading test held agents to read it,
so its formulas, its condition words, `bench()`, `r()`, `p()`, `condition()`,
`monte_carlo(...)`, `doc`, comments and the canonical text are the spec's, a
look's `monte_carlo(...)` taking `only` and `without` besides, which a spec's
refuses ("A look's population says which devices draw mismatch, ...", below);
its file comment, its SPDX header, is a spec's too, and a look's description
stands in its queries' docs. Its words are refused in a bench and a spec as any
word that their files lack, `look(...)`, `query(...)`, `altered(...)` and a
query's keywords by the reader's signatures and `v` and `i` by the expression's
conversion ("A look's columns and formulas are converted in a mode of their own,
...", below), which the reader's tests hold of each word in both files
(look_tests.rs). Its model's every field is made at random and printed and read
back, as a bench's and a spec's (print_tests.rs, by a maker of its own, so that
the benches and the specs made are those of before). Since step 4 of
proposals/done/looks.md the tables of a look's test's queries are built ("A
look's tables are a directory of Arrow IPC files, ...", below), since step 8
those of a query that simulates, of a pool of the look's own ("A query of a
look's that simulates is planned in a pool of the look's own, ...", below), and
since step 7 those of an activity's query, of the block's electromigration pool
("An activity's query reads the block's electromigration pool through what its
first round publishes of its entries, ...", below). *Rejected:* a look in the
spec's file (a spec is an input of planning, reports and the datasheet, and a
look is written where a spec isn't, in a scratch package, another module or of a
sweep's variant); a look as BUILD attributes alone (no conditions' algebra, no
formulas, no columns); its reader, printer and checker in read.rs, print.rs and
check.rs themselves (check.rs is 6,000 lines); `trace`, `measures` and
`analysis`, the reading test's earlier words, which both its readers misread
(proposals/done/looks.md, "What the reading test found").

**A query of a look states one source: `test = "<name>"`, a test of the block's
spec, whose calls the spec's pool holds, `activity = "<name>"`, an activity of
the spec, which the electromigration pool simulates at each condition of the
block's use, or `simulate = [...]`, the measures that a pool of the look's own
plans; `where`, of a test's or an activity's, chooses among the calls that exist
and plans nothing, `conditions`, of one that simulates, plans its calls as a
test's conditions do, and `measure`, of a test's, keeps one of its measures by
its label; and each may state `columns`, `window`, `keep_bias_point`, `seeds`,
`named` and `doc` (proposals/done/looks.md, step 3).** The reader and the
structure refuse a query of no source or of two, and a keyword that its source
doesn't take, each saying what to write instead, `named` of an activity's, whose
simulations no type names (proposals/done/looks.md, step 10). A measure that a
query simulates is `bench().<instance>`, named by its instance's name unless
labelled, an
`altered(bench().<instance>, testbench(...), <parameter> = ..., at = pvt(...))`
or an instance written whole, each of the last two labelled, and any of them
alone, as `monte_carlo(..., samples = n)`, which may say which devices draw
mismatch, `only = [...]` or `without = [...]` ("A look's population says which
devices draw mismatch, ...", below), or as `wiring_ablation(...)` ("A look's
wiring ablation is a population of the wiring's parts, ...", below); no
gradients' cases, which the drawn layout's fingers shift. `testbench(...)` in
`altered(...)` names no fixture, as it replaces the parameters of the instance's
own; an instance written whole is written as a bench writes one, its doc too,
which an instance copied from the bench keeps, but names its fixture as a look
reads the bench's, `logic_transfer(bench().transfer, ...)`, and inside
`testbench(...)` too, `testbench(bench().transfer, ...)`: the bench's own
spelling, `logic_transfer(transfer, ...)`, is refused in a look, where the
fixture's name is bound in the bench alone; and it is of no type named as
`simulate`'s words, `altered`, `bench`, `gradients`, `monte_carlo` and
`wiring_ablation`, which a file reads as themselves. Two measures known by one
name are refused, as each names its calls. `seeds` are samples' numbers, from 1,
each once, one or more, and refused of an activity's query, whose calls are of
no population (proposals/done/looks.md, step 7); `named`, simulations' names,
each once, one or more; `columns = []` reads as no columns, which the printer
writes as none; `keep_bias_point = False`, as none. A column is a bare term,
`v(net("outp"))`, `v(net("DUT/X1/mid"))`, `i(source("VDD"))` and, of an
activity's query and of one that simulates, `i(term("DUT/M1.d"))`, named by its
vector, as the format writes it, `v(net("outp"))`, or a column computed of terms
and labelled with its name, `vod := v(net("outp")) - v(net("outn"))`
(proposals/done/looks.md, step 13; "A look's column is an expression over the
rows of one plot, ...", below), so that two columns of one name, which the
proposal refuses, are refused by the reader and the structure alike, and a
computed column without a label is refused. *Rejected:* one keyword for choosing
and for planning (they are two things, one choosing among calls that exist and
the other planning calls, which the reading test's readers told apart by their
words); a query without a source, of the target's (a look of several kinds of
query, as the proposal's example, would then be several files); `analysis`, a
word that chose a kind of plot (a query exports every kind that its calls' types
planned, and the bias point is read with `keep_bias_point`).

**A look's columns and formulas are converted in a mode of their own of an
expression's conversion (`expression::look_tree`), which alone admits `v` and
`i`, each of which takes one reference and names a vector of a plot, a name of
the evaluator's tree, `v()`, the kind's word, `net()`, and the name as a key
(`vector_of`), as a statistic is a name of it, and the three words of a complex
value's, `phase(x)`, `real(x)` and `imag(x)`, calls of the evaluator's that its
list of a look's alone names (`PARTS`); none is a function of `FUNCTIONS`, which
stays as it is, so that a bench's and a spec's expressions refuse them as any
name of no function (proposals/done/looks.md, "How the code is laid out", and
step 13).** The mode is a conversion's, in its conversion of calls and in
`holds_own`, as a statistic is admitted by the mode that a spec's tests' own
expressions set. A look's formulas are converted in it too, and one that reads a
vector, calls a complex value's word or reads such a formula above it is a
column's (`spec_format::columns`), which a column reads and no table exports; a
look's window is converted as a spec's formula is, and reads its formulas of
values alone. The printer lays a term out as an atom, as `q(...)`, never broken.
*Rejected:* `v`, `i`, `phase`, `real` and `imag` as functions of the evaluator's
`FUNCTIONS` (every file's expressions would read them, and a spec's would type a
vector that no spec has); a look's own expression language (two languages of one
arithmetic, which a computed column's checker would type apart); a formula of a
look's that reads a vector refused (the proposal names one,
`t = v(net("out")) / v(net("inp"))`, which a column `loop := t / (1 - t)`
reads).

**A look's column is an expression over the rows of one plot, evaluated row by
row by the evaluator's second walk (`quantity::evaluator::rows`), whose one rule
admits a word: row *i* of its result reads row *i* of its operands and nothing
else; it is a bare term, or computed and labelled, and reads the look's formulas
and the query's columns before it, each typed by the checker that types a
formula before anything simulates and typed again of each kind of analysis that
a call runs, complex of an AC analysis (proposals/done/looks.md, step 13).** The
arithmetic is the formula language's as it stands: its operators, `abs`, `exp`,
`ln`, `log10`, `max`, `min`, `sqrt`, `to(...)` and the conversions of decibels,
`amplitude_db`, `power_db`, `amplitude_ratio` and `power_ratio` (decibels and
ratios, steps 1, 2, 3, 4 and 6), a value in dB and a level composing by ratio as
its step 4 states, a product's dB added, a quotient's subtracted and a power's
scaled, at each row as of a value (`Step::Binary`'s and `Step::Power`'s
`logarithmic`), and its units, in which like units cancel since its step 5:
`v(net("out")) / v(net("inp"))` is in `V/V`, of no dimension, so `1 - t` is in
`1` and `q("1 V/V") - t` in `V/V`, and `t / (q("1 V/V") - t)` is in
`(V/V)/(V/V)`; a ratio's level in dB is `amplitude_db(abs(x))`, where
`20 * log10(abs(x))` is the same figure as a number, in `1`, not a value in dB,
and a voltage's level against 1 V is `to(abs(v(net("out"))), "dBV")`. A
crossing, a settling time, an integral, a derivative, a filter, a spectrum and
an unwrapped phase read along the axis and are no word of a column's, and
nothing pairs two plots. Of an AC plot each vector is complex: `+`, `-`, `*`,
`/` and a whole power take complex values, and `abs(x)`, its magnitude, as
numpy's and the gain types' is, `phase(x)`, its phase in degrees within -180 and
180, and `real(x)` and `imag(x)` give a real one; every other function, a level
and a conversion but by a scale refuse one ("A look's column is a second walk of
a checked expression, ...", in Quantities and units). The format's checker types
each column and each column formula of real vectors, a net's voltage in V and a
current in A, as a plot stores them (`look_columns.rs`): whether a vector is
complex is a plot's, which the look's program types again of, of each kind of
analysis that a call's first stage runs where the check plans the first round
(round.rs), and always of each plot that the tables write
(`spec_look::columns`), a column that refuses a complex value refused of an AC
plot by the query's name with the fix of narrowing the query, usually with
`measure`. A name of one part that a column reads is a column formula, a column
before it, or else a formula of values or a word's field, `r()`, `p()` or
`condition()`, which every row reads as one value, at the condition that the
call simulated at, as the plot is of it, where a window reads its formulas at
the condition as the test writes it, so that one formula may be one value in a
window and another in a column where an instance's `at` sets another condition
than its test's. A column of a test's query reads the axes of the block's own
that its test sweeps, which the format's check sweeps beside the look's
conditions, whether or not its `where` names them, a query that simulates those
that its `conditions` sweep, and an activity's query none, as its calls are at
its block's use's conditions, which state none: the format's check refuses its
column, and its window's bound, that reads one, itself or through a formula of
values or of columns, which carries the axes that it reads (look_columns.rs,
`Typed`; step 7), though a look that also queries a test that sweeps the axis
types the read. The look's program holds each call of a test's query and of one
that simulates to them, refusing one whose condition has no value of an axis
that its columns read, itself or through a formula (`read_at_each_call`). Of a
query's `named`, the check holds a call to its columns where its first round
shows a simulation that the names keep, and leaves a call that the round doesn't
plan, or shows none of the names of, to the tables, which read what the names
keep; and the check and the tables evaluate a window where a plot that the names
keep is a transient's or an AC analysis's, whose axis it is of, as a call that
the names keep no plot of may have no value of what its columns or its window
read (steps 10 and 13); the tables evaluate no window of an activity's query of
the bias point either, as a capture has no axis. An activity's column is of its
stored entry's transient, whose rows are real, at the condition that the entry
simulated, and the conditions that share the entry share its table where their
columns read the same values (activity_rows.rs). The check reads nothing of the
electromigration pool, whose use's conditions are its outputs, so the tables
refuse, by the query's name, an activity's column or window that has no value at
a call's condition, as they refuse its `where` (step 7). A column formula reads
the formulas above it, of values and of columns alike, a column every formula,
and a label that a formula names is refused, and so is one that a plot's axis's
name is, `time`, `frequency` or `sweep` (`spec_format::columns::AXES`), which
the tables hold of each plot's own axis too. Calls of one query that read one
stored plot in one range of rows name one file where their columns read the same
values alike at every row, which the tables key the file by, so that a column of
a call's condition, `v(net("a")) / condition().vdd`, has a table of each supply
of one session that two supplies share. The lowered spec of a pool of the look's
own takes the look's formulas but its columns'
(`spec_format::columns::value_formulas`; step 8), which its planning reads none
of. A row out of an operation's domain is what IEEE arithmetic gives it, as
numpy gives it. A look's formula, column and window read none of what a spec's
expectations and formulas alone read, `process()`, `pdk()` and `layout()`, of
the block that a check reads and a look's tables read none of, which the checker
refuses at each, as a call's scope has no block (`look_formula`, check.rs). In a
plot's table a computed column is named by its label, of kind `computed`, in the
unit that its operators give, a bare term's keeping its vector's kind, and of an
AC plot, whose every vector is two fields, a real column's imaginary part is 0,
as the frequency's is; a capture's column is of its one row, NaN where its
operating point wasn't found. Changing a query's columns solves nothing, as leg
4 of the proposal's worked exploration showed of the StrongARM: a column added
ran the tables' action alone (framework_tests/private/looks, `decisions`), and
the OTA's loop gain, `T / (1 - T)` of its follower's response, is at its lowest
frequency the type's `dc_gain` to the bit and, interpolated as the type
interpolates, its unity-gain frequency and phase margin (`loop`). *Rejected:*
the condition as the spec writes it, as a window's (an instance's `at` would
divide a plot's rows by a supply that it wasn't simulated at); a column's kinds
of analysis held by the format's check (it plans nothing and knows no analysis);
a computed column named by its text (a reader names the columns that it reads,
and the proposal labels them); a refusal of the whole column at a row out of a
domain (a transient that starts from rest has `v(net("out")) / v(net("inp"))` of
0 over 0 at its first row); a computed column's kind the registry's name of its
dimension (most units of a column, `V*A` or `(V/V)/(V/V)`, are a product that
the registry names no dimension of); a real column of an AC plot as one field
(the plot's format writes every vector of a complex plot as two, and an edit of
its writer, which the solver's kernel links, would simulate every session
again); a test's query that repeats its test's sweep in its `where` to read an
axis (the test's conditions say what its calls are at); a label of an axis's
name refused only of a query whose calls run that axis's analysis (a label names
a column of every plot of the query, and which a call runs the format's check
doesn't know); a plot's file shared by its stored plot and rows alone (two
calls' columns of one session read their own conditions).

**A look's check holds it to the bench and the spec of its block, the schema
that a spec check checks them against, and its target's stated sources
(`check_look`), and the look's program to what reads the block under test, its
PDK's conditions and its schematic (ledare/spec/look), and each test's query's
terms and window to the first planning round of the schematic's spec pool, where
the target reads that pool and the round draws no layout, and each query's that
simulates to the first planning round of the look's own pool on the schematic,
where the target plans one and the round draws no layout
(proposals/done/looks.md, steps 3, 4 and 8).** It checks the look's structure
and formulas, as a spec's, each read somewhere; each query's source among those
that the target states, and the target's each among those that a query reads,
both ways, `postlayout` where a query reads a test or simulates; each name, a
test or an activity of the spec, a test's measure by its label, a bench's
instance; each axis of a `where` or a `conditions` of a value that it has,
expanded through the look's formulas; each term that a column reads, itself or
through a column formula, of each fixture whose plots its query reads, a net's
voltage of a net but the fixture's ground, which is 0 V by definition and which
no simulation binds (proposals/done/looks.md, step 4), a source's current of a
voltage source, a path inside the block of the fixture's element of the block
under test, and a terminal's current of an activity's query and of a query that
simulates, but not of its bias point, which plans no meter, so that the block's
nets keep their bindings in the capture (step 15), and of no test's query, whose
pool meters nothing; each column and column formula typed as a formula is, of
real vectors (look_columns.rs; step 13), and of an activity's query, a column
that reads no axis of the block's own; a window's two bounds of one axis's unit,
s or Hz; and of an activity's query, a window in s, as its one plot is its
transient's, and a `where` of the condition's own axes alone, as its calls are
at its block's use's conditions, which state no axis of the block's own
(proposals/done/looks.md, step 7). The look's program then holds each test's
query, with a `where` or without one, to the tests that the pool that it reads
runs, the spec pool before layout or, of a look after layout, the pool after
layout, as the pool's target gives the runner them (`spec_runner::plan::checked`
on the tests that the pool's `RunnerPoolInfo.tests` name, the runner's
`--test`): a query of a test that a sweep's variant's `tests` don't name, of one
that measures a simulation that the block's `unsimulated` leaves out, or, before
layout, of one that needs the drawn layout, which the pool before layout leaves
out (`defers_layout`), is refused, the last naming `postlayout = True` where the
block has a layout, whose check after layout runs it. It matches each test's
query's `where` against the test's conditions as the runner resolves them
(`conditions::resolve`), from the spec and the PDK's conditions, its sign-off
voltage limits among them, whose cap on a supply can drop or merge conditions,
and of a look after layout against those that its check after layout runs, a
subset where the test's `after_layout` narrows them, by the runner's own
selection (`spec_runner::plan::effective_test`, whose indices into the full list
a call's id keeps): a `where` that names an axis that the test's conditions
don't state is refused, so that a test of no conditions, which runs at one
condition, the nominal one, however many calls a population gives it there,
refuses any, and each condition of each branch of a `where`, a product that its
sum adds, a formula that adds products distributed over the product's other
factors, agrees with a call that the pool runs on each axis that the branch
names, a value of the block's own axis in either's unit, so that
`corners("ss") + temperatures(125)` chooses each call at ss and each at 125
degC; and it holds each path inside the block to what its kind says that it
names on the block's source schematic ("A look's vector says what kind of thing
it is read of, ...", below). It reads the block under test of the block's spec
pool before layout as it is before its children's forms are spliced into it
(`RunnerPoolInfo.unspliced_block_under_test`), so that it draws nothing: the
spliced one would draw each child whose form is extracted, its layout, its
extraction and its LVS, which a test holds no file that the check reads to be
made by, at any depth (framework_tests/private/child_forms). So what only an
extracted circuit has it doesn't prove: an `extracted_net` of a test's query or
of one that simulates, after layout or of a block whose pool splices its
children's forms, as a piece of a wire, `v(extracted_net("DUT/y.t1"))`, is left
to the look's tables, which read the pool's netlist (proposals/done/looks.md,
step 4), and the check's output names each. A net, a terminal or a port that the
schematic lacks is refused of every query, and an extracted net of an
activity's, whose circuit is never extracted. A query that simulates is typed by
what its measures reach of the bench alone: their instances, the bench's,
altered or written whole, those instances' fixtures, and the bench's formulas
that what is the bench's of them reads, through the formulas that those read, at
the axes of the block's own that the spec's tests and the query sweep, and each
axis that a measure reads, through its instance and its fixture, held to the
query's conditions, which sweep it where they read it, refused at the measure.
What `altered(...)` replaces and an instance written whole are the look's: a
diagnostic of them stands in the look's file, and they read the look's formulas
and none of the bench's, as a look writes a value where the bench names one,
while what the bench's instance keeps reads the bench's. A spec's check types
the whole bench at the axes that its tests sweep together, which a look can't: a
query of the StrongARM's `bench().offset` at the nominal condition sweeps no
`common_mode`, which the bench's `decided_common_mode` reads, and isn't among
what the query reaches. The program loads the files once, through the format's
crate and the runner's loading and conditions modules (`spec_fixtures`), the
bench and the spec checked as a check reads them (`load::loaded`, which keeps
the schema that it checked them against), and a test's effective conditions
through the runner's plan, and is a program of its own, apart from
`spec_runner`'s, so that an edit of it runs no pool again. The check plans the
first round of the schematic's spec pool through the pool's own targets, its
stage 0's simulations (`SimulationsInfo.simulations[0]`), which each type's
program plans and nothing solves; of a variant whose children's forms are
extracted, or a grandchild's through a child's own forms, whose round would
draw, it plans none (`_first_round_draws`, ledare/look.bzl). Of each call of
each test's query that the round plans, chosen as the tables choose them
(calls.rs), it holds that each simulation that runs an analysis other than noise
saves each path inside the block that a column reads, among its type's probes;
that a query that states columns has calls that run more than noise; that its
window, evaluated at the call's condition, is of the axis of each transient or
AC analysis that it runs; and that its columns type of the vectors of each kind
of analysis that it runs, complex of an AC analysis (round.rs; step 13); and of
each query, that each of its `seeds` is a sample of a population of its calls.
Of a query's `named` (proposals/done/looks.md, step 10), it holds the names
against the round's simulations of its calls, each by the name that its type
gave it (`StageSimulation.name`), and the terms, the kinds and the window
against those that the names keep, of a query of the bias point the names alone:
a name that none has is refused, with the names that their types gave, where
each call is planned in the round and none is of a type that searches (its
description's `search`), as the first stage is then every stage. Of a query of
the bias point, `keep_bias_point = True`, it holds none of the analyses' rules,
as such a query reads the operating point that every simulation keeps, which
holds more nets by a rule of its own, found by the stage's index's bindings,
which only the tables read and hold ("A look's query of the bias point, ...",
below; proposals/done/looks.md, step 6). What the round doesn't show the tables
hold when they are written, each by the query's name: a test that the check
before layout leaves to the check after it, as the StrongARM's `gradient`, which
the round doesn't plan, a term or a window of what a search plans after its
first stage, a name of a query of a search, which its later stages may have, as
the StrongARM's `"fine scan"`, and a query of a variant whose round would draw.
Of a query that simulates it plans the first round of the look's own pool on the
schematic alike (`<name>_simulations_plan_0`'s simulations), which builds the
block under test and plans, through each type's program, and solves nothing,
where the round draws no layout, as the spec pool's, and holds its terms and its
window to it as a test's query's: a term inside the block is saved by its type's
probe or by the look's save beside the probes, which the round's simulations
state (proposals/done/looks.md, step 9), and a round that saves neither, which
only another look's pool would give, is refused, as the tables refuse it in any
stage (`terms::unsaved`). `<name>_plan`, `manual`, lists each query's calls of
the first round of the pool that it reads, the spec's or the look's own, after
layout the extracted pool's, each with its id, its condition as written and as
simulated, its seed and its first stage's simulations, their names, analyses and
probes, and of the look's own pool, its sessions ("A query of a look's that
simulates is planned in a pool of the look's own, ...", below), and solves
nothing. Of an activity's query the check reads nothing of the electromigration
pool, whose first round reads the layout's circuit of a block with a layout, so
it doesn't prove its `where` or that the pool saves its paths, which the tables
and `<name>_plan` hold ("An activity's query reads the block's electromigration
pool through what its first round publishes of its entries, ...", below).
*Rejected:* typing the whole bench at a query's conditions (a query's conditions
needn't sweep what its measures don't read); a lowered spec of each query as a
test of no expectations, checked as a spec (a test of no expectations is
refused, and stays a spec's refusal); `where` matched against what a call
simulated at (an instance's `at` would hide a test's own condition); a `where`
matched on every axis that any of its branches names (a branch of a corner alone
would be held to the nominal temperature, at which a test of -40 and 125 degC
has no call); `where` matched against each of a test's conditions after layout
(a condition that its `after_layout` leaves out is one that the pool after
layout never ran); a query of any test of the spec (a sweep's variant's pool
plans the tests that its sweep names alone, and a pool before layout leaves out
a test that needs the drawn layout, so that a look of another would read calls
that its pool never ran); the spliced block under test (a look of a variant
whose child is extracted would draw the child's layout); every path that the
schematic lacks refused (a look after layout couldn't read a piece of an
extracted wire, which only the extracted netlist has); the check in the runner's
program (every spec pool's planning runs it, so an edit of a look's check would
run each again).

**A look's tables are a directory of Arrow IPC files, `<name>`, a `manual`
target of `ledare_look`, which the look's program writes (`look tables`) of the
spec's pool that its test's queries read, before layout or after it, the
metadata of `calls.arrow`, `figures.arrow` and `plots.arrow` stating the block
and the PDK: `calls.arrow`, a row for each call that a query exports, keyed by
the query and the runner's id of the call, `<test>/<index>/<measure>/<sample>`;
`figures.arrow`, a row for each field of each measured call's result;
`plots.arrow`, a row for each plot of each call, keyed by the call, its stage,
its simulation's place among the call's simulations of that stage, its
analysis's place among the simulation's and the plot's role; and
`plots/<n>.arrow`, a query's columns of one stored plot within its window
(proposals/done/looks.md, step 4).** The tables and `<name>_plan` are given the
same selection of the spec's tests as the look's check, `--test`,
`--unsimulated`, `--defer-layout` and `--layout` of the pool that the look's
queries of tests read (`_selection_arguments`, ledare/look.bzl), and choose
through one function, `calls::chosen_calls`, which refuses what the check's
`chosen` refuses, a query of a test that the pool doesn't run, by the runner's
`plan::checked`, and a branch of a `where` that matches no call that it runs,
and chooses the conditions that it holds them to (`selected`), so that the three
can't choose apart. A query's calls are those conditions: of the test's that the
pool runs on its netlist and its PDK (`plan::effective_test`), each that agrees
with a condition of a branch of `where`, a product that its sum adds, on the
axes that the branch names, `corners("ss") + temperatures(125)` each at ss and
each at 125 degC, every one without a `where`, each by its place in the test's
full list, the condition as the spec writes it; and of each, by the planner's
own code (`effective_samples`, `conditions::monte_carlo`, `gradients` and
`overridden`; calls.rs), `measure` keeping one measure, and `seeds` the samples
of a Monte Carlo population, sample *k* seed *k*, a call of no population and a
gradient's case kept; a seed that no call has is refused, as a `where` that
matches none is. A call's row holds its pool, `spec`, `look` of a query that
simulates, whose id is `<query>/<index>/<measure>/<sample>` (below), or
`electromigration` of an activity's, whose id is `<activity>/<index>` (below),
its netlist, `schematic` or `extracted`, an activity's always `schematic`, its
test, none of a query that simulates or of an activity's, its measure, none of
an activity's, its activity, none but of an activity's, its index and its
sample, none of an activity's, its condition as written and as simulated, which
differ where its instance states `at = pvt(...)`, and of an activity's in the
passive corner where its stored entry stands for several conditions, each its
corner, its passive corner, its temperature in degC, its supply as a fraction of
the nominal, each axis of the block's own in the unit that the first call names
it in, which the field's metadata states, and its gradient; its seed; and its
status, `measured`, or `refused` with the error's words where its extraction
gave none or the runner refused it (`figures::decode_result`), or, where its
session records an analysis of one of its simulations as failed
(proposals/done/looks.md, step 11), `aborted`, of any that aborted, or
`failed after`, where its analyses only followed an abort in the same reading of
the circuit (`tables::call_failure`), with ngspice's words, the log's tail
(`log`), and of `failed after` the abort's plot, `<session>/<file>` (`abort`),
which may be another call's; a failed call has no figures, as its extraction is
its error. A figure's row is a leaf of the call's result as `spec_fields` walks
it by its descriptor (ledare/spec/runner/fields.rs): its path as a spec writes
it, `cycles[1].reset_low`, `voltages["tail"]`; its kind, `quantity`, `number`,
`boolean` or `string`; and its value, a quantity's number and unit, a number, a
boolean as 0 or 1, or a string's or an enum's text, none where its type left it
unset. The walk is a crate apart from `spec_runner`, whose program every spec
pool's planning runs, so that an edit of it runs no pool again; the verification
view keeps its own walk (`results::flatten`), which shows a repeated field as
one curve or one table and skips what isn't set, where the look's gives each
element and each unset field apart. A plot's row holds its seed, its session's
digest, its rows, what became of its analysis, `completed`, `aborted` or
`failed after` (`outcome`), of a capture of the reading that kept it, and its
file, which a noise analysis's spectrum, `noise`, and totals, `noise_totals`,
don't have, as no term names a vector of them, and neither does any plot of a
query without columns, which gives its calls and figures alone, and is held to
its window as one with columns is, its plots' rows those that the window keeps.
A plot's table is its axis, of a transient, an AC analysis and a DC sweep, and
then each column, a bare term's named by its word and its name, without its
kind, `v(outp)`, `v(DUT/tail)`, `i(VDD)`, its vector as the plot stores it,
found by the simulation's bindings in the stage's index, a fixture's net's, a
voltage source's, a probe's by the probe as its type spells it, or a look's
save's by the save as the look spells it (`stages::Labels`, `inside`), or of an
activity's by what its stored entry publishes, and a computed one's by its
label, of the vectors that it reads so (step 13; "A look's column is an
expression over the rows of one plot, ...", above), as float64 in its unit, a
complex vector as its two parts, in the format of a simulated plot, which
`waveforms_write` writes; calls of one query that read one stored plot in one
range of rows name one file where their columns read the same values alike at
every row (step 13), and two queries never share one. A plot's table states the
block and the PDK, as every table does, through the keys that `waveforms_write`
adds to a plot's schema since step 12, which changed the writer that the kernel
links anyway, and a plot's table of a plot that is cut short is marked as its
stored plot is (`ledare.waveforms.failed`). No row is thinned: a window keeps
the solver's rows from the last at or before its start to the first at or after
its stop, of a transient's time or an AC analysis's frequency, and a plot of
neither, a DC sweep's or an operating point's, is exported whole. A call's plots
are read by a walk of its simulations' analyses that records each one's outcome
and goes on (`stages::walk`), where the runner's `stages::plots` stops at the
first plot missing or of no bytes, a break's second run's plot among them, of
role `shunt`, an AC plot of its own beside its first run's, `ac`, whose window
it takes (the walk names each plot of `Outputs` but a noise analysis's totals,
which the look reads beside its spectrum, and the capture, a query of the bias
point's): of an analysis that failed, its plot is read as stored
(`Session::plot_as_stored`), the window keeps the rows stored within it, none
where the abort came before its start and none refused outside them, and a plot
that ngspice never wrote, or of no rows, is a row of none, with no file. The
action holds what the check can't, each by the query's name: a call that the
pool didn't plan; a term that a call's simulation doesn't save, in any stage; a
window of another axis than a plot's, or outside what a plot stored, with the
range that it stored; a name of `named` that no simulation of the query's calls
has, in any stage, below; and columns of calls that run noise alone. A query of
the bias point is built since step 6 ("A look's query of the bias point, ...",
below), a query that simulates since step 8 ("A query of a look's that simulates
is planned in a pool of the look's own, ...", below), and an activity's query
since step 7 ("An activity's query reads the block's electromigration pool
through what its first round publishes of its entries, ...", below). The action
reads the look, the bench, the spec, the types' descriptions and a pool's block
under test, the pool's last round's plan, each stage's index and simulations,
its results' directories and its collected extractions, ordered after the
removal of its stale results through the last plan, as every reader outside a
pool is, and maps each plot as the runner's readers do: of the spec's pool, none
of a look whose target reads no spec pool, of the look's own, each flag
`--own-...`, none of a look that plans none, and of the electromigration pool,
each flag `--electromigration-...`, but the extractions, which it has none of,
with what its first round published of its entries, none of a look that reads no
activity. The tables are the target's declared outputs, so a build that names
the look with `--remote_download_outputs=toplevel` downloads them and no plot or
session result of the pool where the tables' action is a hit of the remote cache
or runs remotely, as leg 7 of the proposal's worked exploration showed against
an HTTP remote cache (proposals/done/looks.md, step 5). Where the tables' action
runs locally, as a new or edited look's first build against a cache alone does,
it reads the pool's results' directories, plots and sessions' results among
them, and they arrive. It also downloads what any other action that runs locally
reads, and the removal of a pool's stale results runs locally (`no-remote`,
`no-cache`, ledare/spec/stale_results/stale_results.bzl) and reads the pool's
requests, 164 files and 1.47 MB of the StrongARM's spec pool; a switch for that
removal belongs with remote execution (proposals/done/looks.md, "Not proposed").
Its tests read the tables without PyArrow, through the plots' package's dumps
(ledare/tests/look_test, of a fixture's pool cheap enough for a wildcard, and
framework_tests/private/looks, `manual`, of the StrongARM's). *Rejected:* a
call's condition as simulated alone (a `where` reads the condition that the spec
writes, which an instance's `at` changes); a plot's table's column named by its
vector's label, `v(DUT/d\[3\])` of the term `v(DUT/d[3])` (a reader writes the
term, and a label's escaping is the label's); a query without columns' plots
left out of `plots.arrow` (their sessions and rows say where the call's data
is); the window applied in the solver's request (it would give a type's
extraction another plot than its own: proposals/done/looks.md, "Not proposed");
the walk of a result's fields in `spec_runner` (every spec pool would plan again
at each edit of it).

A plot's row holds, since step 10, the name that its simulation's type gave it,
`name`, null where it gave none, as `stages::Simulated` gives it; a query's
`named` keeps the plots of the simulations so named, of a query of the bias
point their captures and their devices, of every stage, in any kind of query,
and chooses nothing else: each call keeps its row of `calls.arrow` and its
figures whatever the names keep of its plots, and a call of which they keep none
has no row of `plots.arrow`; the rule of columns of calls that run noise alone
is held to the simulations that they keep, where they keep any. A name that no
simulation of the query's calls has, in any stage, is refused by the query's
name, with the names that their types gave, which the look's check can't refuse
of a search, whose later stages it doesn't plan (above). An activity's query
takes no `named`, as no type names an activity's simulations. Its tests read a
fixture's type that names its one simulation, `named_operating_point` of
ledare/tests/scheduling_test, which no test of the fixture's spec measures, in
the look's own pool of ledare/tests/look_test (`own`), whose session is the
block's check's, as a name is in no request; and the StrongARM's fine scan of
its decision threshold, the guide's `fine_scan`, `manual`
(framework_tests/private/looks/guide), which reads the check's pool and
simulates nothing (proposals/done/looks.md, step 10). *Rejected:* a call whose
plots the names keep none of left out of `calls.arrow` (its figures were
extracted of every one of its simulations, and a reader would lose the call that
its query asked for); a name absent from the first round refused by the check of
a query of a search (the StrongARM's `"fine scan"` is its second stage's);
`named` planning fewer simulations (a type's call plans what it plans, and a
look can't plan one simulation of a call: proposals/done/looks.md, "A look and
its measurement type"); the library's operating point named, for a fixture (a
name that says nothing of what the simulation is, in every block's stages'
files).

**A look's tables are read in Python with PyArrow, through
`@ledare//ledare/spec/look:tables`, a public library that opens a look's
directory as PyArrow tables, and through `<name>_python`, a `manual` and
`testonly` target of `ledare_look` that runs a Python script, or a line given
with `-c`, with PyArrow and numpy, and the tables' directory, absolute, as its
first argument (proposals/done/looks.md, step 5).** The library maps
`calls.arrow`, `figures.arrow`, `plots.arrow` and, since step 6,
`devices.arrow`, gives the block and the PDK that their metadata states, a
plot's table by the file that `plots.arrow` names, refusing one outside the
directory, each plot of a call with its row, and a column's unit; `open_runfile`
finds the tables by a target's runfiles path, for a project's own test or binary
that takes them as data. `<name>_python` is a `py_binary` whose main the macro
generates to name the tables by their runfiles path, so that it needs no
argument of its own under `bazel run`, as a test's data, or from bazel-bin with
its runfiles built, and depends on the tables, so that one command builds and
reads them. `bazel run` runs a program in its runfiles, so a script's relative
path is resolved against the directory that `bazel run` started in,
`BUILD_WORKING_DIRECTORY`, as the datasheet's and the tables' renderer resolve
their outputs, and the script runs there, its own directory first on its path,
as `python script.py` runs it: a file that it writes lands beside the user, and
it imports a module beside it. Its tests are of the fixture look that a wildcard
builds (ledare/tests/look_test, `pyarrow_test` and `python_test`); the guide's
examples are held to the checker by their `<name>_check` and to the guide's text
by a test that compares them (framework_tests/private/looks/guide). *Rejected:*
the tables' path as the binary's `args` (lost where the binary runs as data or
from bazel-bin); a script's path resolved in the runfiles (`bazel run`'s working
directory, where no user's script is); the script run in the runfiles (what it
writes would land in Bazel's output tree); a reader of the look's own in the
library (PyArrow reads the format).

**A look's query of the bias point, `keep_bias_point = True`, reads the
operating point that each simulation of each of its calls keeps after its
analyses, its capture (ledare/toolbox/ngspice/docs/decisions.md, "Every
simulation keeps an operating point ..."), in place of their analyses' plots: a
plot of one row with no axis for each simulation and seed, and `devices.arrow`,
a row for each quantity of each device that the capture lists; each term found
by the stage's index's bindings, and one that the capture lacks refused by its
name when the tables are written (proposals/done/looks.md, step 6).** A
capture's row of `plots.arrow` is of role `capture` and of no analysis, so that
a reader tells it from an `Op` analysis's plot, and its table,
`plots/<n>.arrow`, is the query's columns, each of the capture's one value, in
the format of a simulated plot; a query without columns lists each capture with
no file and gives its calls, their figures and `devices.arrow`, as a query of
the analyses gives its calls and figures. A window keeps a capture whole, as it
keeps an operating point's plot, and isn't evaluated of it, of a test's query,
of one that simulates or of an activity's (step 13). The capture holds the
voltages that the deck's analyses save of connected nodes, the currents that
they save of sources, and the voltage of each net inside the block under test
that the deck could name, before layout every one but those whose path is too
long for ngspice, after layout the schematic's nets that resolve to a node; so a
term is found as the pool binds it, by the bindings of the testbench's own nets
and sources and of the schematic's nets (`Bindings.nets`, `sources` and
`part_nets`, a probe's `probes` where none of those names it), and needs no
save: a term inside the block that no type probes is read here where an
analysis's plot would refuse it. Of an activity's query, a term inside the block
is found by what its stored entry publishes of its path, through the same
bindings, as of its plot, and its devices are named by their cards,
`METERED<k>`, as its metered testbench places the block's devices flat and no
binding joins them to the schematic (proposals/done/looks.md, step 7). A term
that no binding names, or that one names and the capture's plot hasn't, is
refused at its call, its simulation and its stage, by the term, as the look's
check plans no round that shows the capture and can't prove it. A row of
`devices.arrow` holds its query, its call, its stage, its simulation's place,
its seed, the device, its card and its piece, its class, the quantity, its
value, none where the listing gives none, and its unit: the device by its
schematic path inside the block under test, `DUT/M1` or `DUT/X1/MN`, the
fixture's element of the block first, where the simulation's bindings join its
card to one (`Bindings.parts`), after layout as the layout's places and units
name it, and by its card's path otherwise, `VA` or `DUT.X9`, as the view names
an unjoined card; its card and its piece stay, as several cards may be of one
schematic device, its fingers. The session's result holds no unit, so each
quantity that a listing can hold has one unit in one place,
`sim_capture::LISTED` (ledare/sim/capture.rs), which a test holds to the ngspice
simulator's listed words (`deck_words::LISTED`), and a quantity that it lacks
has none. The join is the verification view's, moved below it into the crate
`sim_capture`, which the view's Schematic tab and the look both read, the view
reading its quantities' words there too, and the Schematic tab its units:
js/tab_schematic.mjs is written at build time of its template,
js/tab_schematic.template.mjs, each string `"@unit:<word>@"` the unit that
`LISTED` states of the word (ledare/view/spec/tab_units.rs, which refuses a word
that no listing holds), so that the module's tokens are those that it was
written with and esbuild bundles it to the same bytes. The crate names no page's
key, which stay the view's (op.rs, `net_key`), so that the view's bytes stay as
they were: its tests hold that, and the bundle and the OTA's verification views
before and after layout were compared with main's, byte for byte, when the
template was made. Where the capture's operating point wasn't found, which its
listing says and which fails no session, its row of `plots.arrow` says so,
`solved` 0, where a found capture's is 1 and an analysis's plot's null, with
columns or without, so that a reader tells a capture that holds no value from
one whose solver gave NaN; its plot's row is there and holds no value, each
column NaN, a placeholder, as a plot's table holds no null; and it lists no
device, as the listing lists none. The library reads the column
(`ledare.spec.look.tables.solved`). Its terms are still found by the bindings. A
query that simulates reads the bias point alike since step 8, of its own pool's
stages ("A query of a look's that simulates is planned in a pool of the look's
own, ...", below). A capture that follows an aborted analysis in its reading is
recorded so and its plot marked (step 12), and its table is marked too.
*Rejected:* the capture's plot exported whole (a reader names the nets that it
wants, as of an analysis's plot, and a capture of an extracted block holds
thousands); a term held to the type's probes, as an analysis's (the capture
holds every schematic net that a deck could name, which is why a query reads
it); one table of every capture of a query (a call of several simulations has
several captures, each a stored plot, as `plots.arrow` lists them); a device
named by its card alone (after layout a schematic device is several cards, which
the view's join already names); a unit inferred from a quantity's first letter
(`cd` is a capacitance and `id` a current); a null of a capture that wasn't
found (a plot's writer, which the kernel links, writes no null, and an edit of
it would simulate every session again); a capture's NaN alone (a reader couldn't
tell it from a solver's NaN, and a query without columns would keep nothing of
it); a row of `devices.arrow` of no device (that table is a row for each listed
quantity); `outcome`, a word of the statuses of steps 11 and 12 (it says what
became of an analysis, and a capture that wasn't found fails nothing); the tab's
units imported from a module that the build writes of `LISTED` (esbuild doesn't
inline an imported constant in a bundle that it doesn't minify, so the page's
bytes would change), and the tab's literals kept beside the table with a test
that they agree (two places that a reader keeps apart).

**A query of a look's that simulates is planned in a pool of the look's own, the
spec pool's rule given the look's file (`look`, ledare/spec/simulation.bzl),
whose first round's `spec_runner plan --look` checks the look as its check does
and lowers each such query to a test with no expectations, which the planner's
code plans, each call `<query>/<index>/<measure>/<sample>`
(proposals/done/looks.md, step 8).** The lowering is the crate `spec_lowered`
(ledare/spec/runner/lowered.rs), which the runner's program and the look's read
alike, so that the calls that the pool plans are those that the look's check,
its plan's listing and its tables choose (calls.rs): a test named as the query,
at its `conditions`, none of a query of the nominal condition, of its measures,
`bench().<instance>` a measure of the instance and
`monte_carlo(..., samples = n)` a population of it, each named by its label or
its instance's name; so a call's index is its condition's place among the
query's conditions as the runner resolves them, and the tables key it by the
query and that id, as a test's query's by the query and
`<test>/<index>/<measure>/<sample>`. The lowered spec's formulas are the look's
of values and of conditions, none that reads a plot's vector, a column's. The
lowered tests are never read or checked as a spec's: the runner first loads the
bench and the spec as a check does, then reads the look and checks it
(`check_look`), which types the bench by what each query's measures reach and
holds that its conditions sweep the axes that they read, with the sources that
the look reads, a pool of its own among them, as the target's `reads` are its
`<name>_check`'s to hold, so that an edit of them plans no pool again. Whether
the look reads an extracted circuit the rule says, by the target's `postlayout`
and the block's children's forms (`--look-postlayout`, `--look-spliced`), as the
block under test is the schematic's in the round that the check of a look after
layout reads. `altered(...)` and an instance written whole are planned since
step 9 ("A look's query that simulates saves each net inside the block ...",
below); `--test`, `--unsimulated` and `--defer-layout` with `--look` are
refused, as a look's pool takes none of a check's filters. A query's `seeds`
choose the samples of each Monte Carlo population that the pool plans, which the
lowering gives the planner beside the lowered tests (`plan::plan_kept`, which a
check's `plan` calls keeping every sample): each kept sample is planned whole,
every stage of its search, by its place in the whole population, which its id
keeps, `sample/0/offsets/16` of seed 17, and its session is the PDK's chunk of
seeds that holds it, which the check's population's is too; a call of no
population is planned whatever the seeds, and a query without them plans every
sample. A sample that `seeds` leave out is neither planned nor in the tables,
and a measure of which they leave every sample out plans nothing and is held to
no stage, its type's search's though it be: the planner holds a measure to the
schedule's stages only where it plans a call of it, so that a look of 12 samples
of the StrongARM's `threshold`, whose type needs three, and 30 of its `offset`,
keeping seed 17, plans `.../offsets/16` alone in one stage, and one keeping seed
3 is refused there, as `threshold`'s third sample needs its three. A seed that
no population of the query has is refused as the query is lowered, at its place,
before anything plans (`spec_lowered::refused_seeds`), by the check that the
look's check holds a test's query's seeds to as well, so that the pool, which
may be built alone, refuses what the look's check refuses. A query that
simulates reads the bias point, `keep_bias_point = True`, as a test's query
does: each of its simulations' captures in its own pool, its terms found by the
pool's stage's index's bindings, so that a net inside the block that its type
doesn't probe is read of the capture, which needs no save, as the look's save of
it is of its analyses' plots (step 9). The rule given `look` plans in the stages
that the look's target states (netlists_and_simulation.md, "A pool's stages are
declared by the number that its block or its variant states: ..."), gives the
runner `--look`, with `--look-postlayout` and `--look-spliced` where they hold,
in place of a check's `--unsimulated`, `--defer-layout` and `--test`, refuses
`tests`, and gives a check's pool's outputs, `SimulationsInfo` and
`RunnerPoolInfo`, of no tests and leaving none to the check after layout; its
later rounds, `advance`, `gather`, `extract` and `collect`, read neither file
and run unchanged, and a check's planning's arguments are as they were.
`ledare_look` with `plans` declares `<name>_simulations`, on the schematic, and
with `postlayout` too `<name>_postlayout_simulations`, of the extracted netlist,
each `manual`, each of what its block's check's pool takes: the block, its
circuit from its schematic (`<block>_<pdk>_schematic_circuit`), and before
layout the files of a variant's child forms through the variant's
`<block>_block_under_test_files`, with the splice, which the rule reads where
the variant carries forms alone; after layout, its layout, its extraction and
its LVS report. Their names are the functions of ledare/block_targets.bzl that
ledare.bzl declares those targets by. The check plans the first round of the
pool on the schematic where that round draws no layout; of a variant whose
children's forms are extracted it plans none, and then a measure that the pool
can't plan fails the pool's build, which `<name>_plan` and the tables build, and
a term that a simulation doesn't save the tables' build. The tables read the
pool of the look's netlist, and `<name>_plan` lists, of that pool's first
round's index, which its compile action writes and nothing solves, each session
once, by its request's digest, which names it (`Member.session`), its set and
the calls whose simulations it holds, and whether the index of the block's spec
pool's first round of the same netlist holds a session of the same digest and
set of models, which is what it knows: whether a build solves a session is a
cache's to say, which any build's session of the same request can answer where
the build maps paths, the check's or an earlier look's, so the listing predicts
none; a search's later stages aren't planned yet. ledare/tests/look_test's
`own`, the resistor's current at 40 degC and the third of its population of 12,
which its `seeds` keep alone, are sessions that the fixture block's check plans
for its `keyed_statistic` and its `statistic`, cheap enough for a wildcard,
whose test reads its listing and its tables; framework_tests/private/looks's
`shared`, the StrongARM's `decisions` at ss, 125 degC and a common mode of 0.8,
and sample 17 of its `offset`'s population of 30, which its `seeds` keep alone,
are the check's sessions, whose tables' build, with the check's pool built, ran
no `LedareSimulate`, each a cache's hit, and whose test is `manual`. *Rejected:*
the lowering in `spec_runner` (sign-off's planners and readers link it, so that
an edit of it would plan their pools again) or in the format's crate (sign-off's
programs link it too, and lowering a query is planning's, not the format's); the
lowered tests checked as a spec's (a test of no expectations is a spec's
refusal, which stays a spec's); a rule of its own for a look's pool (two rules
of one pool's rounds would drift, and the tables read a pool of the look's own
as they read a spec's); the target's `reads` given to the pool's planning (an
edit of the look's target that changes no query would plan its pool again); the
look's own pool on the block under test that the block's spec pool built, rather
than one of its own (the rule's first round builds its block under test as a
check's does, so that the rule stays one, and of the same inputs it gives the
same bytes, so the same requests); every sample of a query's population planned
and its `seeds` filtering only what the tables export (a query of one sample of
30 would plan and simulate every chunk of the population's seeds, the cost that
`seeds` exist to avoid).

**A look's population says which devices draw mismatch, `only = [...]` or
`without = [...]` after `samples` on a query's `monte_carlo(...)`, each a list
of parts, `part("DUT/MFP")`, instances or devices by their paths from the
testbench, which the planner gives each of its samples' conditions as
`Condition.mismatch_mask` (proposals/done/mismatch_budget.md, step 2).** The
format's `MonteCarlo` holds them in a oneof, each a `References` of paths with
their places; `only = []` deals no device on the mismatch models, the matched
baseline, and crosses as `none`. The reader (look_read.rs) refuses both keywords
together, `without = []`, anything but a `part(...)` of a part's form
(`MASKED`), a path given twice and a path under another of the same list, and
sorts the paths, which the printer writes after `samples`, sorted; the look's
structure holds a model's mask to the same rules. `spec_lowered` carries the
population, its mask with it, to the lowered test's measure; the planner
(plan.rs) and `calls::chosen_calls` give each of its samples the mask
(`conditions::Mask::of` and `conditions::monte_carlo`), at an instance's own
condition too; `Condition::proto` writes it, and `hooks::condition_of` reads it
back, so that a condition crosses whole. A check's populations carry none, so
its plans and requests are those of before. `<name>_check`, which plans the
first round and compiles nothing, holds the paths' syntax; whether a path names
an instance or a device of the testbench, whether `only` selects a device that
varies, and whether a mask splits an extracted block's pool are the compile
action's to refuse, when the look's pool builds
([netlists_and_simulation.md](netlists_and_simulation.md#the-simulator), "A
Monte Carlo sample's condition can say which devices draw mismatch ...").
`<name>_plan` lists the mask among a call's condition as simulated,
`mismatch of DUT/R1 alone`, `mismatch of every device but DUT/R1` or
`mismatch of no device`, and the tables gain no column, as the query names its
group. ledare/tests/look_test's `masked`, of a fixture of exactly two resistors
that vary (ledare/tests/divider_test), holds the one-seed baseline's one call at
each condition, the every-seed baseline's figures alike at every seed, each
resistor alone equal, seed for seed, to every device but the other, the two one
session, and the full query's transients the check's sessions, cheap enough for
a wildcard. *Why:* a mismatch budget is a look of a query for each group, whose
tables pair each group's samples with the check's by seed ("A spec's
`monte_carlo(...)` varies every device that varies, ...", below). *Rejected:*
paths out of order refused (the order says nothing, and the canonical order is
the printer's to give, as `//:format` gives it of any order written); a path's
existence held by `<name>_check` (it compiles nothing, and the compiler holds
every caller to one contract, which a second check would drift from); a word of
its own for the baseline, `none = True` (`only = []` says it); `without = []`
accepted (it says what leaving it out says); a column of the tables for the mask
(the query names its group, which a column would repeat at every row).

**A look's wiring ablation is a population of the wiring's parts, each left out
alone, whose cases one function makes of the block under test (#678).**
`wiring_ablation(bench().decisions)` wraps any measure of a query that
simulates, after layout, to find which of the wiring a figure comes of. It plans
a call for each case at each condition: `all wiring`, `no wiring`, `C`, `R`,
each class of capacitance, `C a|b`, and each net's resistance, `R a`. What a
condition then states, and what a compile program does with it, is
[netlists_and_simulation.md](netlists_and_simulation.md#the-simulator)'s, "A
simulation's condition can leave out part of one extracted block's wiring, ...".

- **One function, `spec_wiring_cases::cases`,** takes the lowered look and the
  block under test that its pool plans on, reduced or not, and gives each
  measure's cases. The planner has them beside the tests (`plan::Own::ablated`)
  and `calls::chosen_calls` by the same function, so that a call's id ends in
  the same case's place for both. Both give it the block of the look's own pool.
  A look that reads the spec's pool too has two, and a `pex` that reduces the
  wiring leaves each the wires that its own pool's loop breaks cut, so the
  look's program takes the own pool's as `--own-block`, apart from `--block`. A
  lowered measure has no population, and `Lowered::ablated` says that it is one.
  On a circuit that isn't extracted, as the schematic on which `<name>_check`
  plans, the only case is `all wiring`, so that the check holds the columns and
  the window as of any query. The crate is apart from `spec_runner`, which
  sign-off's planners link.
- **The listing and the tables hold each call's case to the condition that its
  pool planned,** and refuse one that differs, naming both
  (`calls::Call::another_case`), as nothing else would show that a figure stands
  under another case's name.
- **`all wiring` states no ablation,** so that its request is that of the same
  query without the word. That is the check's where the pool's block is. A look
  whose loop breaks aren't the spec's has another block where a `pex` reduces
  the wiring.
- **A net and its mirror image are left out together,** by the symmetric and the
  mirrored pairs of the block and of each block placed in it, at any depth. A
  placed block that is its own mirror image pairs its inner nets by its own
  pairs, and one of a pair by the other's. A net that one of its ports carries
  out is its parent's, whose pairs give it an image or none. The walk is the
  symmetry check's (`flat_mirror`, in ledare/circuit since), which says by
  `Pairs` which pairs count: the check compares a block by its own mirrored
  pairs and leaves a placed block's to that block's check, where here they
  count, as an amplifier may declare no other and its inner nets would come
  apart into one-sided classes. Where the pairs contradict each other each net
  is alone, and the listing says why.
- **A group that the look names counts as one net,** by its name,
  `together = {"slices": [net("DUT/mid0"), net("DUT/mid1")]}`, in every class,
  as `C slices|vdd`, and as `R slices` (wiring_groups.rs). `net(...)` and
  `port(...)` list a net, `port("DUT/X1.p")` the one that the block around X1
  has there, and `part("DUT/XD")` every net inside a placed block that no port
  carries out. The author says what belongs together, which no rule here finds:
  a parent's nets on an amplifier's inputs have no image where only the
  amplifier's own pairs swap them, and are apart without a group.
- **A group is found of the schematic alone,** so that `<name>_check` refuses,
  each at its place, what the pool's planning would after layout: a net without
  its mirror image, which would take out one side of a pair; a net listed twice,
  in one group or two; a group with a net's name, whose cases would read as the
  net's; a `part` that is a device or has no net of its own; what isn't inside
  the block or isn't in its schematic. A net on a port is written as the port
  (`port("DUT.outp")`), as a column's is. A group's name has the form of a
  net's, a letter or an underscore and then letters, digits and underscores, so
  that no name of a class reads two ways.
- **A class's name is of the names that sign-off gives nets,** `XC/tail`, and
  its message of their flat ones. The condition carries the name (`case`), so
  that whatever describes a condition, in any round, names the case.
- **The order is of falling capacitance, then of names,** and resistance after
  it by names. So `largest = n` keeps the first *n* classes, each at its place,
  and makes the others `C rest`.
- **A net that a loop break of the measure cuts, and its mirror image,** keep
  their resistance in every case, `R` and `no wiring` too, and have no case
  `R a`, which the listing says. The break finds its cut in the net's
  resistance, and the image's taken out alone would be an imbalance that the
  case makes. So `R` takes out exactly what the cases `R a` do, as `C` does what
  the classes do. A group with such a net keeps the resistance of all its nets,
  by the same reason, so that naming one takes less out in `R` and `no wiring`.
  The break's terminals are those that the planner resolves (`plan::inside`,
  `plan::resolved_terminal`). `spec_runner breaks`, which finds such nets before
  a `pex` reduces the wiring, makes no cases.
- **More than 200 cases without `largest` are refused,** with their number, as a
  layout has them and no author wrote them. The refusal names both ways to have
  fewer, `largest` and a group. With `largest` nothing is.
- **No case is one that a compile program refuses,** which would end the stage
  for all: one that leaves nothing out isn't made, so that a wiring of
  capacitance alone has no `R`; and a query that reads a net on which no device
  is, or a placed block's port on one, itself or by its type's probe, is
  refused, as a case can leave the net without a card.
- **A call that can't be measured is a row that says why,** as any call's,
  except that a search whose `advance` raises fails its pool's round, as in
  every pool ("An error that a measurement type's plan or advance answers with,
  ...").

The format refuses the word in a spec, a population in it or around it,
`extracted_net(...)` in its query's columns, whose node some cases lack, `seeds`
beside it, and a target without `postlayout = True`. `<name>_plan` lists the
cases with their capacitance. Tests: wiring_cases_tests.rs;
`//framework_tests/private:wiring_cases_test`, of five extractions; and in
`//framework_tests/private/looks`, `wiring_test`, of the buffer's delays, and
`two_pools_test`, of a look that reads the spec's pool too. *Why:* a figure that
falls short after layout raises the question of which wiring does it, which a
downstream project answered by editing decks by hand for a day. *Rejected:* a
kind of a measure's population in the format's model of a test (no spec has it,
and every reader of a spec's populations would need an arm for it); the cases
made in the planner as it builds each testbench (the look's choice of calls
builds none, and would find a break's net another way); the images that the
symmetry check compares by (a placed amplifier's input pair would be left out
one side at a time, which measures an imbalance, with nothing to say so); the
order by names alone (`largest` would move each case, and who reads the listing
looks for the largest); a failure's case read off the message (a flat name
doesn't give its path back, as a net may be named `X1.out`); a query of a net
without a device let through (one refused case fails the pool's whole stage); a
group that lacks an image completed with it (the listing would say `slices` of
nets that the look doesn't list).

**A look's wiring ablation writes each figure's table as text, one small file
beside the Arrow tables, and its calls' cases into two columns of `calls.arrow`
(#678, step 3).** The action that writes the tables writes
`wiring_ablation/<query>/<measure>/<figure>.txt` (ablation_tables.rs), with no
attribute, target or Python to ask for it.

- **`calls.arrow` has `wiring_ablation`,** the case's name, by which a script
  pairs cases, as a redraw moves a case's place in its call's id, **and
  `wiring_ablation_capacitance`,** what it takes out, in F, null of an `R`; both
  null of any other call. Only a look with the word has them, as an axis of the
  block's own is a column only where a condition names it, so that every other
  look's tables are the same to the byte.
- **A file is named by the figure's field,** each run of characters but letters,
  digits, `_`, `+` and `-` one dot, so that a shell needs no quotes. Its first
  line is the field in full. Fields of one name share the file, each under its
  own first line.
- **Its head says what holds for every table:** how far a `pex` reduced the
  wiring, by the tables' metadata's words, then why no net has an image and
  which nets keep their resistance, by the plan's (`round::notes`). The wiring
  is that of the look's own pool's block, which the cases are of
  (`Lowered::wiring`). The metadata of a look that reads the spec's pool too
  gives that pool's: 28 nodes of the OTA's in `two_pools`, where the cases have
  35\.
- **A table for each condition,** headed by the condition as simulated, by the
  plan's words (`calls::shown`), and a line that names the columns. The classes
  follow their reference, `C` or `R`, each kind by the size of its effect on
  this figure, and those of equal effects in the cases' order. What a case takes
  out is written as the plan writes it.
- **A table's figures share one unit and one number of decimals,** so that its
  points line up and a difference needs no unit: the prefix suits the largest
  figure, and `all wiring` and the largest effect have four digits or more. No
  figure has more than nine, as a smaller effect is the solver's noise. An
  effect that the decimals don't show is 0 without a sign. Where no prefix
  suits, as of a plain number, the table has one exponent below 1e-4 and from
  1e9.
- **An infinite figure is a figure,** as a decision that is never made. Beside a
  finite `all wiring` its difference is infinite, so that it is the largest
  effect of its kind. Where `all wiring` is infinite, a finite figure is the
  finding: its difference is infinite and it comes first, the figure farthest
  from the infinity before the others, and one that stays infinite has no
  difference, which the table says. A NaN is no figure.
- **What there is no number for is said, not left blank:** `unset` where the
  type left the figure unset or its list is shorter, and `true` or `false` of a
  boolean. A case that couldn't be measured is under a line of its own, with its
  status and the one line that a check gives of the error
  (`rounds::headline_and_detail`), an exception without its traceback, which
  `calls.arrow` has. Without a figure of `all wiring` the table says that there
  are no differences.
- **The classes of a kind have a sum only where each and the whole have a finite
  difference,** as a partial sum would read as the classes acting on each other.
  A line says which has none, as a missing sum would read as a mistake.
- **A list of more than 100 elements has one file,** of the list's own name
  (`MOST_ELEMENTS`), which says how many there are and that `figures.arrow` has
  them. Such a list is samples: the mirror bank's `output_step` gives seven of
  4,226 each, which made 29,600 files of 122 MB. A map whose keys are numbers
  counts as a list.
- **A figure that no case changes has its file too,** so that a script needs no
  rule for which files there are. A figure that no case measured has none, as
  only a result says which fields it has; `calls.arrow` says why each failed.

Tests: ablation_tables_tests.rs, and
`//framework_tests/private/looks:wiring_test`, which holds a file's numbers to
`figures.arrow`. *Why:* who asks which wiring does it wants the sorted table,
and every reader would write the same join. *Rejected:* the columns in every
look, null, as `activity` is (each look's tables would change for a word that
few write); a function of the look's Python library, a target of its own, an
attribute that asks for the text, or one file of every figure (the proposal's
"Decided"); each figure with a prefix of its own (1.02 ns under 927 ps doesn't
compare at a glance); a sum of the classes that have a figure, with a note (the
number is what is read); a long list left out without a file (who looks for it
learns nothing).

**A look's query that simulates saves each net inside the block that its columns
read of its analyses' plots, beside its type's probes and apart from them, and
plans `altered(...)` and an instance written whole as instances of a bench held
in memory beside the bench's own (proposals/done/looks.md, step 9).** The
lowering (`spec_lowered`) gives each query's test the paths of its columns'
nets' voltages inside the block, the schematic's and an extracted circuit's,
`v(net("DUT/tail"))` and `v(extracted_net("DUT/tail.t1"))`, each once, sorted
(`Lowered::saves`), a bare term's or one that a computed column reads, itself or
through the column formulas that it reads (`spec_format::columns::computed`,
step 13), none of a query of the bias point, whose capture holds the block's
nets; the planner writes them in each of the test's calls' compile inputs
(`CompileCall.saves`, protocol.proto; `plan::Own`), and `gather` gives each of
the call's simulations, of every stage, those that its type doesn't probe
(`Simulation.saves`, compile.proto; `rounds::saving`), and refuses a type's
simulation that states any, as a type saves what it reads by its probes. A PDK's
compile program takes the list as part of the compile contract: the ngspice
simulator's saves each after the probes on the analyses' save line, resolved as
it resolves a probe, their vectors sorted and each only where no vector before
them saves the node, so that a save of a probe's node by another spelling saves
it once and the order of a look's columns changes no request (deck.rs, `saved`);
refuses a save that the simulation's probes name, one named twice, and any of a
simulation that breaks a loop (adapt.rs); and binds each apart from the probes
(`Bindings.saves`, index.proto, bindings.rs), which the pool gate's `held` holds
as it holds a probe's. The runner gives a type's program its probes alone
(`stages::decoded`), so the type's results are what they were without the save,
and the look's reader finds a save by its own binding
(`stages::Labels::inside`). An empty list changes no request: proto3 writes no
empty repeated field, and a deck of no saves is the deck that it was. The
compile program's tests hold that a save changes the save line alone
(deck_tests.rs, batch_tests.rs); acceptance_e2e_test.rs solves a transient of a
diode and an RC ladder with the look's save of a net and without it on both
PDKs, two sessions, and the type's results and every vector of the plot without
the save are the same to the bit; the pool gate found the resistor
preamplifier's 5 pools, 13 stages and 519 requests the same across the change,
which ran no solver's action; and the change's build of leg 3 of the proposal's
worked exploration (framework_tests/private/looks's `tail`, `manual`) found the
StrongARM's 164 spec pool sessions in the disk cache, solved its one transient
that saves `DUT/tail`, which `<name>_plan` lists as a session that the check
doesn't plan, as a saved net is in the deck, and held its figures to the check's
of `decisions/11/cycles/0` to the bit. After layout a path may name a node of
the extracted netlist alone, a piece of a wire, which the walk of the extracted
block's cards finds (netlists_and_simulation.md, "Probes walk the circuit.");
the look writes it with `extracted_net`, its check leaves it to the tables, and
one that the netlist lacks fails the pool's compile action ("A look's vector
says what kind of thing it is read of, ...", below). A device's terminal current
is metered, not saved ("A look's query that simulates meters each device's
terminal ...", below), and the voltage at a device's terminal or an instance's
port is read, not saved. The lowering makes an altered instance as the look's
check types it (`spec_format::altered`), and keeps an instance written whole as
it is, each named `<query>.<label>`, which no bench instance's name, an
identifier, can be, nor another's, as a label is an identifier too
(`Lowered::instances`, `Lowered::bench`), with the parts that are the look's
(`spec_format::Owned`): the planner evaluates those by the look's formulas, the
lowered spec's, at the call's condition, and the rest by the bench's
(`scope::Owner`, `hooks::fixture_of`), as the check typed them, and the look's
program reads the same bench of its queries that simulate (`calls::Own`,
`tables::Pools`). A measure's call is still `<query>/<index>/<label>/<sample>`,
and `monte_carlo(altered(...), samples = n)` a population of the instance.
ledare/tests/look_test's `instances`, an instance altered to measure at 40 degC
at the nominal condition, one written whole as the bench writes it, and a sample
of a population of the altered one, are sessions that the fixture block's check
plans, cheap enough for a wildcard, and its `saved`, a NAND's delay saving the
net between its NMOS, holds its plan's listing in `//...`, which solves nothing,
and its figures to the check's to the bit in a `manual` test. *Rejected:* the
saves in the order of the columns (reordering a look's columns would change its
requests, and keep operating points and AC analyses that would otherwise merge
apart); the saves among the type's probes (a type's results hold every probe
that it is given as a voltage, measurement_type.py, so its results would
change); a save of each term whatever the type probes (the deck would save a
probe's node twice); the list in `StageSimulation` beside the simulation (a
compile program lowers the simulation, whose saves its deck holds; the proposal
names compile.proto); an altered instance's parts evaluated by the bench's
formulas, the look's renamed into them (two files' names in one namespace, and
every expression that reads one rewritten); a held instance named by its label
alone (a label may be the bench's instance's name,
`levels := altered(bench().levels, ...)`).

**A look's query that simulates meters each device's terminal whose current its
columns read of its analyses' plots, `i(term("DUT/M1.d"))`, the current into the
terminal, the sum of the currents of the 0 V meters that the compile program
adds of its pins, beside its type's probes and its saves and apart from them
(proposals/done/looks.md, step 15, "A device's terminal current").** The
lowering (`spec_lowered`) gives each query's test the paths of its columns'
terminals' currents, `i` of a path inside the block, each once, sorted
(`Lowered::meters`), a bare term's or one that a computed column reads, itself
or through the column formulas that it reads, none of a query of the bias point;
the planner walks each of each call's fixture by the walk that a break's shares,
with the meter's rules, refusing a kind or a terminal that no look meters before
any type runs (plan.rs, `resolved_meter`), and writes them in each call's
compile inputs (`CompileCall.meters`, protocol.proto; `plan::Own`); and `gather`
gives each of the call's simulations, of every stage, all of them
(`Simulation.meters`, compile.proto; `rounds::metering`), and refuses a type's
simulation that states any, as a type reads what its simulation saves. A PDK's
compile program takes the list as part of the compile contract, the ngspice
simulator's meters and binds each (netlists_and_simulation.md, "A look's meter
of a device's terminal is a 0 V source ..."), and an empty list changes no
request. The runner gives a type's program its probes alone (`stages::decoded`),
so its results are its plot's of the metered circuit, and the look's reader
finds a terminal's meters by their own binding (`stages::Labels::meter`), each
its current's label, whose sum, row by row, of both parts of an AC plot, in the
meters' order, is the column (tables.rs); a meter's vector that a plot lacks
fails the tables' build. The format's check admits `i` of a pin inside the block
of a query that simulates, refusing it of a query of the bias point, which plans
no meter (the bias point read with meters, rejected below), and of a test's
query, whose pool meters nothing, saying to query the measure with `simulate`
(look_check.rs); the look's program walks it on the block's schematic, as an
activity's; and the check of the pool's first round holds that each simulation
that runs more than noise meters each terminal that a column reads (round.rs),
which the tables hold of every stage. `<name>_plan` lists each simulation's
meters beside its probes and the look's saves, and its session as one that the
check doesn't plan, as a meter is in the deck; a metered transient solves on
SPARSE. A metered query's figures are its type's of the metered circuit and can
differ from the check's: ledare/tests/look_test's `metered`, a NAND's delay from
a metered at its lower NMOS's four terminals and its upper's source, whose `mid`
joins meters alone, and saving `mid`, which the meters carry up, holds its
terminals' currents to sum to within 1e-9 of their largest at every row, 1.0e-16
A of 3.3e-4 A, and `mid`'s to 0, and the delays to the check's within 0.1 ps,
which they were within 2.1 fs of, -2.08e-15 s rising and +2.5e-16 s falling
(2026-12-11); framework_tests/private/looks's `recovery`, the resistor
preamplifier's `recovery` measure on sky130A at its nominal condition metered at
its tail source's drain, `DUT/M0.d`, on the tail that the measure probes, holds
the metered call's figures to the unmetered call's within 0.1 mV, which they
were within 2e-14 V of the tail's and 1.1 µV of the most, `ref`'s greatest, and
the tail's least and greatest to the metered column of it, and after layout,
`recovery_extracted`, M0's drain metered at its 16 fingers, each figure within
2.1e-11 V (2026-12-11); and a query that saves nets alone keeps the check's
figures to the bit (step 9; `saved`). The unmetered query of `recovery` is a
session that the block's check plans, as its `<name>_plan` lists.
framework_tests/private/looks's `searched`, the StrongARM's decision threshold
at ss and 125 degC, a search of three stages, metered at M1's drain, holds each
stage's transients, 4 of them, to the drain's column, which rounds_tests.rs
holds of `gather`'s later stage too. *Rejected:* a terminal's current among a
look's saves (a save is a net's vector, which the probe walk resolves; a
terminal's is the sum of a number of sources that only the compile program
knows, after layout of its fingers, and a type's results hold every probe that
it is given as a voltage); the meters in the order of the columns (reordering a
look's columns would change its requests); a meter of a test's pool (the check's
sessions would change, and every pool simulate again); the bias point read with
meters (a meter can carry an internal node of the block, the one that its
terminal was on, up to the testbench, out of the capture's nets inside the block
by which a query of the bias point finds its terms, `Bindings.part_nets`, so
that a capture of a metered deck lacks each internal net that a meter carries
up, where a terminal on a port of the block carries none; a query of the bias
point reads every net of the block unmetered).

**A look's vector says what kind of thing it is read of, and its schematic is
asked whether the path names one, by the check, the plan's listing, the tables
and the planning of the look's own pool alike.** `v` takes a `net`, a `term`, a
`port` or an `extracted_net`, and `i` a `source` or a `term`
(`expression::vector_of`, which keeps the kind in the tree's name of the
vector). `spec_look_paths::walked` (ledare/spec/runner/look_paths.rs) holds each
path inside the block to the block's source schematic, before layout and after:
a `net` whose path a terminal or a port has is refused with the `term` or the
`port` to write, though a net has the name too; one that the schematic lacks is
refused, though a node of the extraction has its spelling; and an
`extracted_net` is refused where the schematic names anything by its path, a
port or a body too, and in a look whose target reads no extracted circuit. Bazel
may run each of the four without the others, so each walks. The runner plans a
look after layout on the schematic too, for the look's check, and is told what
the target reads (`--look-postlayout`, `--look-spliced`), as its block under
test there doesn't say. What reads a pool then goes by the kind: a pin's
reading, or a net's probe or save, extracted or not. A table's columns keep
their names, `v(DUT/M1.d)`, which say no kind: of two kinds of one path the walk
refuses one. *Rejected:* a pin told by its spelling (an extracted node,
`XX1.mid`, has a pin's), with a save where the schematic lacks it (a misspelt
terminal was simulated and refused only once the pool compiled); an extracted
net written `net(...)` (whether a change of the layout can remove it is what a
reader needs to know); the walk in the format's check (it has no circuit).

**A look's query reads the voltage at a device's terminal or an instance's port
that its columns name, `v(term("DUT/M1.g"))` or `v(port("DUT/X1.out"))`, where
it is named, as a probe of that path reads it: of a query that simulates a
reading of each of its calls' simulations, apart from its saves, which stay
nets; of a test's query where the call's type probes it; of an activity's query
the net that it is on, which the stored entry publishes; and of no query of the
bias point but an activity's (proposals/done/names_and_terminals.md, step 5, "In
a look").** Of a query that simulates, the lowering gives its test each pin's
path, each once, sorted (`Lowered::readings`, `spec_lowered::read`), none of a
query of the bias point; the planner walks each of each call's fixture by the
reading's walk, of the PDK's diodes' sides, before any type runs, and writes it
in the call's compile inputs (`CompileCall.readings`), which `gather` gives each
of its simulations (`rounds::reading`). The format's check refuses a pin of a
query of a test's bias point or the look's own, whose capture holds the block's
nets, each at its named node, and no unit's or port's, saying to read the net by
its name or the query's analyses (look_check.rs), and the capture's reader
refuses it too (bias.rs). A query of the bias point reads its capture, which
binds the block's nets by their paths in its schematic, after layout too, as the
compile program binds an extracted block's nets (bindings.rs, `part_nets`, the
node `XX1.mid` as `DUT/X1/mid`), and a type's probes by their own; the look's
check leaves an extracted net, `DUT/XX1.mid`, to the tables, and the capture's
reader reads it of a binding of its name, a probe's or a look's save's among
them (`Labels::inside`), or else refuses it, naming the nested path to write,
`DUT/X1/mid`, the first split of its instances' cards from its net that is a net
of the schematic, no terminal or port, that the capture binds and, where the
capture's plot is stored, whose vector the plot holds, as the tables read it, or
of the binding alone where no plot is, as of an operating point that wasn't
found, whose nested path reads the placeholder's NaN (look.rs,
`nested_spellings` and `capture_hint`; bias.rs), and naming none otherwise, as
of Y1's net `M0.d` beside its device M0, whose nested path, `DUT/X1/Y1/M0.d`, is
M0's drain, which the bias point refuses. The check of the pool's first round
holds a pin among each simulation's readings alone, and a net among its probes
and saves, listing its readings beside its probes where it reads none
(round.rs); the tables read a pin by its reading's binding alone
(`stages::Labels::reading`), never a probe's or a save's of a net that the
circuit names so, as a net named `M1.d` beside M1's drain is, and read it as the
framework's `Result.v` does, each node's rows times its weight, summed from the
first that has a vector, each part of an AC plot apart, a node of the
testbench's ground 0 V with its weight and a reading of the ground alone zeros,
and a net by its probe's or its save's binding (terms.rs, tables.rs);
`<name>_plan` lists each simulation's readings. A test's query reads one where
the type's simulation reads it, its probe of the path, and is refused otherwise
in the words of a net that the type doesn't save, saying to `simulate` it. Its
tests: lowered_tests.rs, the runner's plan tests (tests.rs), and the look's
tables_tests.rs, calls_tests.rs and activities_tests.rs, look_paths_tests.rs,
and the format's look_tests.rs; ledare/tests/look_test's `nand2`, whose
activity's queries read MNA's drain and MNB's source, on `mid`, the net's vector
to the bit, and MNA's source, on the ground, 0 V, of a transient and of a
capture (`activity_test`); framework_tests/private/looks's `grounded`, whose
query of Buffer's activity reads the first inverter's output and the second's
input, on mid, mid's vector to the bit, and the first's `vss`, a child's port on
the ground, 0 V (`grounded_test`); and framework_tests/private/looks's `read`
and `read_extracted`, the resistor preamplifier's `recovery` read at its tail
source's drain and gate, and metered at its drain, whose meter carries the nodes
that the drain's reading reads up to the testbench, its net's vector to the bit
before layout, and after it its 16 fingers' mean, 3.8 mV from the tail's named
node at most over the transient and the gate 2.8 mV from ibias's (2026-12-12;
`manual`). *Rejected:* a reading among the saves (a save is a net's vector,
which the probe walk resolves; a reading is weighted nodes that only the compile
program finds after layout); the bias point read at a terminal (its capture
holds the block's nets at their named nodes, and no unit's or port's node); an
activity's tables trusting what the stored entry publishes (an activity's query
of a body or a port's path, which `<name>_check` refuses, would read whatever
the entry gives where the tables are built without the check); a bias point's
flat extracted node read by the capture's binding of its nested path (it never
read so, where a query that simulates reads the extracted netlist's own nodes,
wire pieces among them, which only the flat spelling names); the look's check
walking a bias point's paths strictly after layout (it refused a flat node that
a type's probe binds and the capture holds, and its hint could name a nested
path that it then refused as a terminal's).

**An activity's query reads the block's electromigration pool through what its
first round publishes of its entries (`SimulationsInfo.entries`,
signoff/electromigration/entries.proto): its calls are the activity's conditions
of the block's use, each `<activity>/<index>` by its place among the pool's
conditions of the activity, its condition as the use states it and as its stored
entry simulated it; its plots are its stored entries', found by their
invocations in the pool's plan, `bench/<k>`; and a term inside the block is the
vector that its stored entry publishes of its path (proposals/done/looks.md,
step 7).** The look's program reads the published message and the pool's plan,
stages and results, and runs no planner, as Ledare's non-test code names no
PDK's (pdks_and_tools.md, "Ledare's non-test code names no PDK or PDK package,
..."); the electromigration pool runs no type's extraction, so it is read
without extractions (pool.rs). `where` is matched as a test's query's is, each
condition of each branch on the axes that the branch names (activities.rs, by
the runner's `spec_runner::matching::{branches, agrees}`, which a `run_only`
mark's conditions share), against the use's conditions as written, so a branch
is resolved without the cap that a PDK's sign-off voltage limits put on a test's
supplies, which the use's conditions don't take; a condition that matches no
call is refused, naming the use's values on the branch's axes, and so is an
activity that the pool plans at no condition. The use's conditions are the
pool's outputs, so the check can't hold `where` to them: the tables and
`<name>_plan` hold it, each by the query's name, and the format's check refuses
what it can prove, a `where` that names an axis of the block's own, `seeds` and
a window in Hz. Each condition that a query chooses has its row of
`calls.arrow`, so that the conditions that differ only in their passive corner
and share one stored entry each have their row, and their plots name one file,
as calls of one query that read one stored plot do (tables.rs). A term inside
the block is found by its word and its path: `v` reads the testbench's net that
the stored entry publishes of the path, `i` the 0 V source that meters the
terminal of the path, whose current is into the terminal, so that the
StrongARM's `DUT/M1.d` names M1's drain by either word, `v` the net that the
drain is on, which the entry publishes of the terminal's path, and `i` its
meter; a path that the entry doesn't publish is refused by its name; and a path
that it publishes on the testbench's ground, which no vector holds, is 0 V in
the tables, as a terminal's or a child's port's path whose net is the ground is,
the NAND's `DUT/MNA.s` or Buffer's `DUT/X1.vss`. The check refuses the block
under test's own ports' paths, though, `DUT/vss`, as of every query, so a port
of the block is the fixture's net, `v(net("outp"))`, as for a test, and the
fixture's ground is refused, 0 V by definition, as for any query. The entry
publishes too, of each terminal of each device of the block but a body, a
MOSFET's `b` and a resistor's `body`, and of each port of each instance inside
the block at any depth, `DUT/X1.out`, the voltage there, the testbench's net
that the terminal or the port is on, a kind of its own (`Path.reading`,
entries.proto; transform.rs, `metered_paths`, a pin's net by the reading's walk
of the testbench), the ground's by its name; the pool's metered testbench is the
block's schematic with each terminal on its net through a 0 V source, so that
the net is the terminal's voltage there (proposals/done/names_and_terminals.md,
step 5, "In a look"). Of an extraction (signoff.md, "Sign-off simulates the
netlist that a target's spec check simulates after layout ..."), the entry
publishes of the same paths the 0 V sources of a terminal's units, whose sum the
tables read, the nets of its units, whose mean they read, the nodes of a placed
block's port by the extraction's weights, and of a net the node that the
extraction names it by; so a look's paths are the schematic's either way, and a
net of the extraction alone stays refused. A diode's both sides are published,
and the look's check takes its diffusion's alone: it walks a pin on the
schematic by the reading's walk, of the PDK's diodes' sides, which refuses a
body and a diode's other side of every query (`spec_look_paths::walked`), and
the tables read the voltage at a pin of the entry's reading of its path, and a
net's of the net's (activities.rs, `published`). em_plan's tests hold each
published reading bound in the stage's index and, simulated, its vector the
voltage at the terminal's own node. Its plot is its transient's, stored from two
of its greatest steps before its last period or whole, in the transient's own
time, and a window that it doesn't reach is refused as a test's is. An
activity's call has no figures, as no type extracts it, and its status is
`measured`; its netlist is the pool's, whatever the target's `postlayout`, as
the entries say it (`extracted`), with how far a `pex` reduced it, which the
plan and the tables' metadata quote. `keep_bias_point = True` reads its stored
entry's session's capture, which every simulation keeps ("A look's query of the
bias point, ...", above). Where the PDK doesn't list the electromigration check
the pool is empty, and the look fails to build, as its check, its plan and its
tables each say (`_electromigration`, ledare/look.bzl). `<name>_plan` reads the
pool's published entries and its first round's simulations, the round's planning
action's outputs, which read the layout's circuit of a block with a layout, so
the plan draws the layout and solves nothing; the check reads neither, and draws
nothing (`look_draws_nothing_test` of framework_tests/private/looks's
`heaviest`). A look of activities alone reads the block under test of its spec
pool before its children's forms are spliced into it, as it reads nothing of the
spec pool. Its tests: activities_tests.rs and tables_tests.rs of the crate;
ledare/tests/look_test's `nand2`, of a NAND whose electromigration pool the
block's sign-off tables build in `//...`, a net inside the block and the
currents into the terminals on it, a window and the bias point
(`activity_test`); and framework_tests/private/looks's `heaviest`, leg 6's first
half, the StrongARM's `positive_at_0_8_of_supply` at ff, whose tables' build,
with the pool built, ran no `LedareSimulate`, and whose test is `manual`.
*Rejected:* the conditions and the vectors rebuilt with the pool's planner (a
look is the framework's, and the planner a PDK toolbox's; #418 made the pool
publish them); the check holding `where` to the pool's first round (it reads the
layout's circuit of a block with a layout, and the check draws nothing); a call
of each stored entry rather than of each condition (`where` chooses conditions,
and a condition is what sign-off's report names); a `where` resolved with a
test's supply cap (the use's conditions don't take it, so a `where` of a use's
supply above the cap would match none); a port of the block admitted as a path
because the pool publishes it (two spellings of one net, and an activity's paths
would differ from a test's); an activity's devices joined to the schematic by
the meters' names (the published message names each meter, not each device's
card, and a name's form is the planner's).

**A repeated source role may bind to a DUT port group at the measurement call
with `sources_for(group, sources, terminal = "p" | "n")`, validated on the
call's effective fixture before simulation and lowered to an ordinary ordered
source list (`proposals/done/port_groups.md`).** The check belongs at the call
rather than the fixture because only the call states which ordered list a
measurement reads; `terminal` is always explicit (`"p"` or `"n"`) because some
benches connect the positive terminal (`cdac`) and others the negative terminal
(`mirror_bank`). Validation runs on one shared path across `.bench` files and
`.look` inline and `altered(...)` calls: it requires a repeated source role,
checks the group exists on the DUT (from the elaborated module, before and after
layout), checks equal length and distinct sources, requires distinct DUT nets in
the resolved fixture (refusing shared-net excitation and resistor-buffered paths
such as `current_dac`, where explicit source lists remain supported), and
verifies at each index that `source.<terminal>` shares the resolved fixture net
of `DUT.<member>` (working even when fixture nets are renamed). In `plan.rs`, a
valid `sources_for` lowers to the identical ordered source list, keeping
`measurement_type.py`, simulation requests, and spec report item keys unchanged
and imposing no output-vector convention. In `bench_view`, `Role.port_group`
retains the authored group name, terminal, and ordered per-member correspondence
(`port → DUT.port → source.terminal` on its fixture net) without collapsing
occurrences; invalid bindings fail during loading before `bench_view` builds,
and member error badges render only if an underlying view already supplies a
member error. *Rejected:* binding groups on the fixture alone (still lets a call
swap sources); defaulting `terminal = "p"` (hides polarity on ammeter benches);
traversing series resistors to match sources (ambiguous over arbitrary
circuits); adding a parallel failed-build bench viewer or fabricating
simulation-to-member error mappings; inferring spec result vector order from
port groups.

## The runner

The runner of benches and specs as data, Rust in `ledare/spec/runner`
(proposals/done/measurements.md, step 5, "The runner, in five MRs"), which
checks a block whose spec is data, the OTA's since step 5: its planning, its
pool, its extractions, its report, the hooks that the checks read and a sweep's
tests of a spec of data. A change to the runner, its actions (`spec_simulations`
and `spec_report` in ledare/spec/simulation.bzl and report.bzl), a block's spec
of data (`ledare_verification`, and `spec_data` and `hooks_spec` of runner.bzl),
what it reads of a block (`ledare/spec/dut`), a spec of data's class
(ledare/spec/data_spec.py) or how a script calls its tests in process
(ledare/spec/data_run.py) reads the entries governing the stages it changes. A
block's verification, `ledare_verification` (ledare/ verification.bzl), is its
bench and the spec that its measurements are held to; "spec" keeps its narrow
meaning, the `.spec` file, a spec check and the `<block>_spec_tests` suites.

**A block's bench and spec are a target of their own, its verification,
`ledare_verification`, which the block names in `verification`: the bench, the
spec, the measurement types (`measurements`), the protos of its messages
(`deps`), of which with the condition's it makes the descriptors, its
parameters' and requirements' messages by name and the module of the gradients
that every spec assumes; and the block's spec checks are the rules
`spec_simulations` and `spec_report`, which read its spec of data of the block's
LedareBlockInfo when the build is analysed and run the runner's actions.** A
variant's macro can't know its block's spec when BUILD files load, as a variant
is in any package (`//blocks/buffer:inverter_x3` of the inverter), so the rules
read it, under the names that the Python check's rules had, which chose between
the runner's actions and the Python's until no block had a Python spec. The
verification can't depend on the block that names it, so it states the
parameters message itself, and the block's `name` fails to build where it isn't
the block's own. A bench held to two specs is two verifications, as the OTA's
and the low-offset OTA's are; blocks that share both name one, as the voltage
divider's two and the double tail's two do; and one stands without a block, as
the sign-off fixtures' specs do (ledare/signoff/fixture_specs). The values of
the requirements stay each block's and variant's, in its files. The verification
bundles its files in one, `name_data_spec` (`spec_data`, a `DataSpec`), and
writes of it its hooks, `name_hooks_spec`, and the descriptor set of `deps` and
the condition's, `name_descriptors`, which `framework_tests`' format tests read;
its `name` returns them, with its two sets of Python apart, in
LedareVerificationInfo, which the block's `name` reads; the block's
LedareBlockInfo's `spec` is the hooks' reference,
`ledare.spec.data_spec:<its runfile>`, its `spec_file` the hooks' file and its
`spec_data` the files, which the runner's actions read, each an input of what
reads it alone ("A spec of data reaches only the actions that read it, ...");
its code, `name_code` and `name_schematic_code`, carries neither
`//ledare/spec:data_spec`, which the programs that read the spec depend on
through its LedareBlockInfo, so that every program that imports a spec by its
reference imports it unchanged; and the types' libraries are apart, the
verification's `name_measurement_types`, which the block's
`name_measurement_types` forwards and the sweep alone carries, as a check calls
each type's program. *Rejected:* `spec_of_data(...)`, a struct that the block's
`spec` took (a struct that a function returns into an attribute, which a
symbolic macro can't take, and the pair called what one of its halves is called,
proposals/done/symbolic_block_macros.md); the bench and the spec as attributes
of the block (the pair would have no name of its own, and the blocks that share
it would repeat four attributes); a verification that reads the block's
parameters message from the block (the block depends on it); the descriptor set
declared by hand, `<block>_format_descriptors` (the verification's `deps` give
every block's and fixture's); the runner's rules beside the block's, of their
own names, as (b) to (d) had them (a variant in another package couldn't choose
them, and their solver actions' keys weren't the Python pool's); the types'
libraries in the block's code (an edit of a type would rerun every program that
imports the block's code, its layout's generator among them); a spec of data's
class naming its messages by the block's code having imported them (the
requirements' tool imports the spec alone, so the class imports each message's
generated module, which the descriptors name).

**A spec of data reaches only the actions that read it, each as an input of its
own, and so do the libraries that import it as a spec's class, never through the
block's code: the runner's actions its bench, spec, descriptors and types'
descriptions; the block under test's action its compiled gradients data,
`name_process.binpb`; the sweep, and a block's tests that run its tests, its
whole file, `name_data_spec`; every other program that reads its hooks, the
requirements' tool, the checks that read its hooks, the children test and a
parameters library, its hooks, `name_hooks_spec`, which an action writes of the
whole file with what the class reads alone; and those of them that import its
class, the class's libraries, `//ledare/spec:data_spec`, which the block's
LedareBlockInfo names (`spec_libraries`), and a children test, whatever its
block's spec, what makes a class of a child's spec of data, where the Rust
programs of the electromigration check's pool, which build its hooks with the
runner's crate, take none.** The verification (`ledare_verification`) makes the
two sets of Python as two targets, `name_spec_deps`, what imports the spec as a
class, and `name_measurement_types`, the types' libraries, which its `name`
gives the block apart in LedareVerificationInfo, so that a program that reads
the spec gets no measurement's code; a block's `name_measurement_types` forwards
the second, as a variant names its block's by a label that it derives and BUILD
files name it (*rejected:* one library of both, or one provider that merged
them, which every program that reads the spec would carry). The hooks' file
(ledare/spec/runner/hooks_spec.rs) holds the spec's DC states and activities
without their docs, its reasons, `no_dc_state`, `no_activity` and `no_steering`,
which reach the checks' reports, the bench's fixtures that the hooks use without
their docs, the formulas that those read, and the files' paths, descriptors and
messages' names, so that its class is the whole file's, by the same name and so
of the same plans' identity, each hook the same testbench
(`//ledare/spec:data_spec_test`); and no test, measurement or type, which the
class doesn't read. Its action refuses, at its place in the source file, a text
that doesn't read and a hook that names no fixture of the bench or binds other
parameters than its fixture's; the checker's other checks need the block's
ports, which the runner's planning checks the whole source against, at its
places, in every spec check. An error that only a hook can show at a check's
condition names the derived text and the source file (`DataSpec.hooks`), as its
places are the derived text's. An action names the file by its path in the
execution root, as `--spec-file` to a Rust program (`signoff_block_files` of
ledare/spec/simulation.bzl), and a test or a sweep by its runfile, in the
class's reference to a Python program; `found_of` reads either. The Python
programs that import the spec's class depend on the class's libraries through
`_block_libraries` of ledare.bzl, from the block's LedareBlockInfo, which a
variant's are its block's, and which a Python spec has none of; a Rust program
that reads its hooks, as sign-off's planners and readers, depends on none of
them, as its action gives it the hooks' bundle, whose hooks it builds with the
runner's crate. A parent's children test, which imports each child's spec as a
class to read its use, takes what makes a class of a child's spec of data from
its children's LedareBlockInfo, whatever the parent's own spec (the buffer's, of
a parent whose spec is data, and the DAC comparator's, without one). With either
in the block's code, which every program of the block carries, an edit of a
bench's `doc` or a test's limit reran the block's layouts and every sign-off
report, and an edit of the format's crate, which the class's extension links,
its layouts and matching reports too, though none of them reads the spec; the
MR's description gives the counts. *Rejected:* the file in the code's libraries
(every program that carries the block's code reran, the layout's generator among
them, for no change of theirs); the whole file to the checks that read the hooks
(an edit of a limit or a doc would rerun them all, and every pool's planning);
files for each kind of reader beyond the two, as one of the messages alone for
the requirements' tool (an edit of a hook reruns the tool's actions, whose
requirements come out the same bytes, so that nothing after them reruns); the
class's libraries in the block's code (an edit of the format's crate reran every
block's layouts whose spec is data, and the checks that carry its code, for no
change of theirs); those libraries in the `deps` of each program that reads a
spec, by its macro (a variant's macro can't know its block's spec when BUILD
files load, so a Python block's programs would carry them too); the hooks
checked first against the block's circuits, for their ports (the circuit is
built of the block's target, which names the hooks' file: a cycle).

**The runner plans a spec check as calls on its types' programs: one action,
`spec_runner plan`, reads the bench and the spec, checks them, and writes two
files a type — its calls (`Requests`, carrying each fixture's `FixtureView` once
by testbench name on `Requests.views`: top-module nets, ground, voltage sources,
and the resolved `ledare.Probe` roles bound by that type's calls, refusing
invalid probes before any type runs, plus condition-free `Plan` requests) and
its separate compilation inputs (`CompileInputs`, carrying each full `Fixture`
once by testbench name, each call's `(id, fixture, condition)` entry and the
block's choices of the simulator's estimates, and no PDK); each type's program
answers its calls with its plans in an action of its own
(`LedareMeasurementCalls`); the runner gathers every type's plans of a round,
each call's against round 0's `CompileInputs`, into the stage's file of
simulations in Ledare's format, each simulation by its call and its position
among the call's (`gathered`, `spec_decode::stages`' `planned`), which the
stage's compile action compiles with the PDK's compile program (`LedareCompile`;
ledare/toolbox/ngspice/docs/decisions.md, "The compile program compiles a
stage's file of simulations, ..."); and a call is named
`<test>/<index>/<measure>/<sample>`, as the Python check named its entries, at
each condition of the test, as conditions.py resolves them, each sample or case
of a population, and at its instance's own condition where it states one.** So a
type's calls are cached apart from another's, and a type's program starts once
per type and round, skipping empty rounds through `answer`, as its decision says
("A measurement type is a program of its own, ..."); a type's extractions and a
search's advances, whose requests name their plots in the pool's results, are
answered in an action of the type's own too, but keyed on results' directories
of the pool, an extraction's on every stage's and an advance's on those of the
stages before its round, so that a change to any session of those reruns each
type's answer, which gives the same bytes where its own sessions didn't change
("A spec check's extractions, a search's advances and a spec view's show calls
name each analysis's plot ...", below); and a call is planned at the condition
at which the Python check planned its entry, so that each request of a port was
the Python's, but the loop's (proposals/done/measurements.md, step 5). Each
expression is typed again in the units of its names' values, the files'
(`scope.rs`), a formula's value its expression's at the call's condition
(`spec_format::Values`), and evaluated by the quantity crate, so that a value
was the double that the Python bench computed; an unset number of a block's
message reads its declared default, which buffa's reflection doesn't give. An
instance's own condition sets its corner, its temperature and its supply, with
an explicit supply above the PDK's voltage cap lowered to that cap ("A
measurement instance's explicit supply (`at = pvt(supply = ...)`) is capped at
the PDK's voltage limit ..."). A search whose `max_stages` is more than the
block's schedule allocates is refused at planning, as a sign-off planner refuses
it. *Rejected:* the types' programs run inside the runner's action (one action
whose key holds every type, so that an edit of one reruns every type's calls);
an action an instance or a condition (a Python start each, where one serves
every call of a type); each call with its fixture (a population of 100 samples
would repeat one testbench 100 times); the runner's own resolution of
conditions, other than conditions.py's (a test would plan at other conditions
than its Python form, whose reports the runner's were held to).

**A spec of data that measures nothing, whose bench instantiates no type, plans
no simulation and is checked and reported as any other: its planning checks the
bench and the spec against the block and writes their mark
(`spec_runner plan --checked=<path>`, given only where no type is), which its
rounds take, and its rounds, extraction and report run on no calls.** A spec may
hold only its layout or its schematic, as Ledare's fixtures' do, `layout().area`
of the cell that the block's layout action drew. The format reads such a spec,
and nothing recorded asks a spec to measure something, so such a spec failed to
build at analysis, a planning action without outputs, where its file is valid. A
block's spec still bounds its power, and its area once it has a layout
([../decisions.md](../decisions.md), "What a use requires of a block is data,
..."; "Every block's spec bounds its power, ..." below): that is what a use
requires of a spec, not a rule of the runner, so this serves the specs that test
a layout or a schematic alone. `//ledare/tests/layout_size_test:measured`'s
checks hold it: their planning writes the mark alone and no type answers a call
or advances (`spec_measures_nothing_test` of ledare/spec_check_test.bzl), the
runner reports them (`spec_measures_nothing_report_test`), as the runner's tests
plan and report such a spec (`a_spec_that_measures_nothing_plans_no_call`,
`a_spec_that_measures_nothing_is_reported_on_no_calls`), and its sweep runs it
(`measured_sweep_test`). A spec whose bench instantiates a type passes no mark,
and the runner refuses one given with a type, so no other check's action
changed. *Rejected:* a measure added to every such spec, an operating point that
each fixture's bench would simulate (some thirty checks' solver work, for what
isn't their subject); the mark written by every check's planning (every check's
planning would rerun, for an output that only a spec that measures nothing
needs); no planning for such a spec (its files would go unchecked until its
report).

**A shared Rust program builds a spec check's block under test, one action a
check (`//ledare/spec/dut:block_under_test`, `BlockUnderTest` of `dut.proto`):
the block under test, from its built schematic circuit
(`<name>_<pdk>_schematic_circuit.binpb`) or extracted from its layout, with its
fingers' places, its units and its scale of the stress, as a fixture of it
alone; its parameters and its use's requirements in binary, checked against the
verification's descriptors; the PDK's descriptor and simulator facts; the
estimates of a mismatch that its samples deal, of the block's choices; the
coefficients of its estimates of a finger's stress, by cell, which what ngspice
read back is held to; what the check's report records of the block (what its
netlist rests on, the estimates of a finger's stress that its fingers take, and
the `places` case); and the figures beside its messages that a spec's
expressions read, its layout's area, width and wiring coupling and the gradients
that every spec assumes (`ledare.spec.ProcessGradients`, compiled from
`ledare_verification`'s `process`).** Every ordinary spec check runs this one
Rust binary (`LedareBlockUnderTest`), declaring no per-check `py_binary` and
starting no Python (step 2 of `docs/proposals/done/block_under_test_in_rust.md`,
after step 1 held it byte-for-byte equal to `dut.py` on all 588 runnable checks
of this repository). The determinism case was dropped at the switch: the program
reads the built circuit from Ledare's deterministic Rust front ends rather than
running a Python generator, and writes no `"determinism"` case in `cases`; only
the `"places"` case stays. A test declaring a custom `dut_module` through
`rules_for_tests.spec_check_report` receives the same `circuit` and
`--process-data` flags and invokes `//ledare/spec/dut:block_under_test` as a
subprocess from runfiles via `//ledare/spec/dut:program` (step 3 of
`docs/proposals/done/block_under_test_in_rust.md`). A spec of data declares no
requirements' message, as a Python spec's class did, so its verification names
`parameters_message` and `requirements_message`, and the gradients data file
(`process`, e.g. `//blocks:process.txtpb`), as the framework doesn't read
`blocks`. *Rejected:* keeping a per-check Python `dut.py` binary (593
`py_binary` targets, Python startup in every check, and duplicated Rust/ Python
logic); keeping Python as a wrapper of a Rust library (still a `py_binary` and
Python startup per check); folding it into `spec_runner plan` (an edit of the
runner would rebuild every block under test, whereas keeping it a separate
action lets unchanged `BlockUnderTest` outputs stay cached); the gradients in
the PDK's descriptor (as "Every spec assumes the gradients that
`blocks/process.txtpb` states, ..." rejects) or in the runner (the framework's,
which doesn't make the assumption).

**A block's `BlockUnderTest` files reach its parents through
`name_block_under_test_files`, a `testonly`, `manual` target per block and
variant with the block's visibility that returns
`LedareBlockUnderTestFilesInfo`.** Each block (`ledare_block`) and variant
(`ledare_variant`, and a sweep's variant via `_VARIANT_TARGETS` in
`ledare/sweep/sweep_parts.bzl`) declares `<name>_block_under_test_files` in
`_block_checks` (and an unfinished or spec-less block's `_library()` exposes the
matching `manual`, `testonly` alias `<name>_library_block_under_test_files` at
library visibility). The rule reads `RunnerPoolInfo.block_under_test` from each
process's `name_<pdk>_simulations` (when the target has a spec) and
`name_<pdk>_postlayout_simulations` (when it has both a spec and a layout),
returning `LedareBlockUnderTestFilesInfo` (`ledare/block_info.bzl`) with
`block`, `label` (the repository-qualified `Label` carried on both
`LedareBlockInfo` and `LedareBlockUnderTestFilesInfo` so child alias matching
cannot confuse two blocks sharing `//package:name` across repositories or a
variant with its same-owner base block), `processes`, `has_spec`, `has_layout`,
`schematic` with its `declarations`, `extracted`, and `children`, and exposing
only the target's own files of them in `DefaultInfo` and in `OutputGroupInfo`
(`schematic` and `extracted`, forwarding `_validation` from the block when
present). `schematic` and `extracted` are
`RunnerPoolInfo.unspliced_block_under_test`, before the target's own
`pex_overrides` and `pex` change them, as a parent states its own. Because Bazel
builds only the actions that produce the requested artifacts, depending on a
pool target for `RunnerPoolInfo.block_under_test` executes only layout,
extraction, LVS, and `LedareBlockUnderTest` — zero `LedareSimulate`,
`LedareCompile`, or `LedareRunnerPlan` actions — and leaves every existing check
byte-for-byte unchanged. Each target also propagates its effective children's
`LedareBlockUnderTestFilesInfo` (a block from its `children`, a variant merging
its `children` overrides over its `base` block's
`<base>_block_under_test_files`), so a variant that inherits children from a
base block in another package still reaches their `testonly` `BlockUnderTest`
files without widening their visibility or creating cycles; and a child named
through an alias needs a sibling `<alias>_block_under_test_files` alias, as for
`<alias>_cells` and `<alias>_schematic_circuits` (whose mismatch is refused at
analysis by checking each child provider's repository-qualified `label` against
`LedareBlockInfo.children`). A spec-less block still declares the target (with
empty `schematic` and `extracted` dicts and its children's providers) and a
layoutless block or variant carries an empty `extracted` dict, so parents and
variants can inspect them uniformly and emit targeted analysis-time refusals
(step 3 of `docs/proposals/done/child_forms.md`). *Rejected:* placing
`BlockUnderTest` files on `LedareBlockInfo` (the block's `name` is not
`testonly`, whereas its spec pools are); duplicating `LedareBlockUnderTest`
actions outside the spec pools (would run the same work twice and risk drifting
from the child's own check); having a parent depend directly on a child's
private `name_<pdk>_postlayout_simulations` target (exposes internal pool
targets across packages and breaks for variants that inherit children from a
base block in another package).

**A pool with `pex_overrides` splices extractions into its schematic in Rust
actions of their own (`LedareSplice`, `//ledare/spec/dut:splice`) after
`LedareBlockUnderTest`, one for each schematic that holds one, from the bottom
up, and leaves every other target's actions as they were.** Without them the
pool runs only `LedareBlockUnderTest` into `block_under_test.binpb` (with no
`splice` executable dependency on plain or post-layout pools). With them,
`LedareBlockUnderTest` writes `block_under_test_schematic.binpb`. `_splice`
(`ledare/spec/simulation.bzl`) walks the blocks below the target (`hierarchy` in
`ledare/block_info.bzl`), and each block that places an extracted one, or a
schematic that does, gets a splice of its own schematic
(`LedareBlockUnderTestFilesInfo.schematic` and `declarations`) into
`spliced/<fields>.binpb`; the target's own is the last. Each splice is passed
`--child=<field>|<form>|<target>|<path>` (with a repository-qualified label when
outside the main repository), of `extracted[pdk]` as `"extracted"` or of a
spliced schematic as `"schematic"`. Where a level is a reduction, the result is
`block_under_test_full.binpb`, and `//ledare/spec/dut:reduce` then reduces the
named blocks' modules, each once, keeping the wires that a loop break cuts, as
of a block's own `pex` ("`pex` states how much ..."). An extracted child's
module takes a digest of its target's label in its name (`own_module`): an
extraction is named after its schematic's circuit, so a block and a variant of
the same circuit would otherwise share one module, and one level. `LedareSplice`
validates each `"extracted"` child as `EXTRACTED` with passing LVS and each
`"schematic"` child as `SCHEMATIC` with non-empty `report.child_forms` (no LVS
required on the intermediate schematic child, since its extracted grandchildren
passed LVS when it was spliced). It swaps only top-module instances whose
`Declarations` field (`Instance.child`) matches a stated field (recording
unplaced fields as `unplaced: true`), verifies each swapped instance's module
matches the child's `schematic.top` and port set, recursively collects all
modules reachable from each placed child's `dut.top` (including grandchildren
brought by `"schematic"` children) and their `Annotated` entries (including
`places` so `bench_view::op::snapshot` joins extracted cards to schematic
devices), drops unreachable modules and annotations, enforces
one-name-one-module equality on both `Module` and `Annotated` across retained
parent sub-modules and all placed children (so an extracted target's module
brought by two children — such as a `"schematic"` child and an `"extracted"`
sibling — deduplicate cleanly while differing definitions fail), clears the
spliced top's `intents` (so axis-mounted extracted children and mixed-form pairs
pass `validate`, while floating-gate checks remain on the source schematic),
checks cycles and ASCII case clashes, re-hashes and renames only the spliced top
(`<base>_<12-hex>`), and canonicalizes the package. For stress estimates on PDKs
such as `gf180mcuD`, it checks the `Annotated.stress_scale` actually emitted
onto every reachable `Cards` module containing PDK device-class MOSFET `X` cards
across all placed children (matching `writer/stress.rs::apply_stress`, so a
MOSFET-bearing child or grandchild with zero eligible fingers still enforces
scale agreement while passive-only children are ignored), compares
`ChosenStress` by effective numeric scale (so default 1 and explicit 1 match,
normalizing merged `own_scale` to `0.0` when default 1 is present), aggregates
placement-weighted `fingers` and sorted unique `ChosenStress.children`
(preserving leaf extracted children's targets from `chosen.children` on
`"schematic"` children rather than collapsing to intermediate schematic
parents), and merges `StressCoefficients`. The spliced `SpecReport` keeps
`netlist == SCHEMATIC` (no own LVS), records each stated field in
`SpecReport.child_forms` (`ChildForm`: field, target, form, module, passing LVS
cell and GDS SHA-256 for `"extracted"`, child resting lines, nested `children`
from `child_report.child_forms`, and unplaced status) and populates
`SpecReport.resting` with the child-forms headline (naming extracted and/or
form-carrying schematic children and any unplaced fields) and `<field>: ...`
child lines (retaining the parent's unprefixed schematic `"without ..."` resting
lines only when the parent's own top module or unswapped sub-modules still
contain schematic MOSFETs, avoiding duplication of schematic MOSFETs already
reported under a `"schematic"` child). Shard merges refuse differing
`child_forms` (`ledare/spec/merges.rs`); `ledare/spec/words.rs` attributes
child-owned `ChosenStress` entries to the leaf children's exceptions files
(skipping parent-exception zero-finger and `own_scale == 1.0` checks in
`estimate_problems` while keeping every netlisted and read-back check), prints
indented `resting` lines in `print_summary` when
`!report.child_forms.is_empty()` (leaving plain targets unchanged), and
`ledare/signoff/table/spec.rs` recursively normalizes `<field>: ...` resting
lines and child-owned stress sentences. *Rejected:* a splice that goes down the
levels itself (it would need each level's declarations and children's files in
one action, for what one level's splice composes); one file of all of a child's
levels from the child's own check (a parent needs combinations that no child's
check has); splicing inside `LedareBlockUnderTest` or Python (would change
actions for targets without forms and add Python startup/protobuf overhead to
every pool); swapping every instance of a child's module transitively across
sub-modules (two targets of one circuit can have two layouts); marking the
spliced report `EXTRACTED` (readers branch on `EXTRACTED` for targets that
passed their own LVS); keeping the parent top's `intents` on the spliced top
(breaks `validate` on axis-mounted extracted children and mixed-form pairs).

**A fixture's testbench is built as `Netlist.build` builds a drawn testbench, so
that its request is the Python bench's: a module of kind TESTBENCH whose one
port is the ground, `gnd`, every Python testbench's, onto which the fixture's
ground net is renamed; its nets sorted; the block under test an instance of its
top module; each other element a device of the value that its expression gives
in the element's unit; named `testbench_` and the first twelve hexadecimal
digits of its content's hash, as `canonical.module_hash` takes it, in a package
with the block's modules, which are canonical as their Python wrote them; and
held to what `validate.validate` refuses of a testbench's own module, in its
words: its names, its port's net, an element given twice, and a resistance or an
inductance that isn't positive or a negative capacitance.** The runner sorts as
`canonicalize` sorts, but not the intents, of which a testbench's own module has
none, and validates that module alone: the block's modules were validated when
their Python built them, by `Netlist.build` or the extraction's reader, and the
rest of the validator, floating gates, intents and symmetry, is of
manufacturable modules. A role that binds the fixture's ground, SPICE's node 0,
whose voltage no type measures, is refused, and so is another net that SPICE
reads as ground, `gnd` or `0` in any case. *Rejected:* the testbench's port
named as the fixture names its ground (a module of other nets, whose name and
request would not be the Python bench's, though SPICE reads the same nodes);
`canonicalize` ported whole (its intents' merging is a schematic's, which a
testbench has none of); no validation, as the checker types each value's
dimension (a load of -1 F planned a request that `Netlist.build` refuses).

**A geometry fixture's picture is checked and rendered by actions of its own
(`<block>_<pdk>_bench_scenes`, `<block>_bench_scenes_test`, and manual
`<block>_<pdk>_bench_render`) from `<block>_<pdk>_schematic_circuit` (and its
optional symbol), leaving `BlockUnderTest` and the runner's simulation pool
unchanged; and `hooks_spec` strips a geometry fixture's coordinates,
orientations and wires into canonical pin-label form (`at = (0, 0)`, no wires,
deterministic pin labels).** Checking and rendering pictures outside the runner
keeps simulation planning independent of schematic symbols and visual layout:
editing an element's `at`, a wire track, or a block's symbol reruns
`<block>_<pdk>_bench_scenes` and never invalidates `BlockUnderTest` or solver
actions. Stripping fixture geometry in `hooks_spec` preserves the same
invariance for every sign-off check and tool that reads a spec's hooks: moving
an element or rerouting a wire leaves `<block>_hooks_spec.binpb` byte-identical,
while changing electrical connectivity updates it. *Rejected:* carrying the
block's symbol in `BlockUnderTest` and validating fixture pictures inside
`spec_runner plan` (couples solver planning to symbol artwork and reruns
planning on layout tweaks); leaving coordinates and wires in `hooks_spec` (would
rerun sign-off checks whenever a fixture drawing is rearranged).

**A spec check's results are shown by `<block>_<pdk>_verification_view`, the
results after layout beside those before it, and before layout alone by
`<block>_<pdk>_prelayout_verification_view`, of a block without a layout one
page under both names (`_verification_view` an alias), manual pages that open on
a top row of their switches and the block's pill and a table of the spec's
lines, a row a line with its conditions as dots on the line's own scale against
its limit, whose detail (its conditions, its values across them, its samples,
how it is measured) opens in a row under it; `<block>_<pdk>_bench_view` is the
same view without results, nothing simulated. Each reads what its checks give a
downstream rule, the reports' shards and the pool's extractions
(`RunnerPoolInfo.extracted`), and their spec through the runner's own loading,
conditions and scopes (`spec_fixtures`), its content a message of its own
(ledare/view/spec, bench_view.proto).** A report's shards, its text, are
compiled to binary by binary_proto's compiler of `ledare.SpecReport` and merged
as the check's test merges them (the reading crate's `merges`); a cell is the
measurement of its test's condition, the condition's index the runner's, by
which a call is named, so that what the call returned, decoded by the types'
descriptors, stands beside it; a group's measurement of a reduction over the
test's conditions, told by its mark (`Measurement.group`) before any joins a
condition, has a place of its own in its line, which then has no condition's
cell ("A line of an expectation held at groups of its test's conditions is its
groups, ..."); what the results rest on is in the words of the spec test and the
tables (`words`). Each line is drawn on its own scale, as a designer reads a
corner sweep against its limit, and the table puts the tightest line first by
one rule in Rust that its header and the summary's "Tightest" read too
(results.rs, `tightest_first`): the report's relative margin; of a margin in dB,
which the report gives none of, the ratio that it stands for less 1, by the
decibels a decade of the ratio that a unit says (`statistic::margin_ratio`,
`ratio_of`): of a level against a reference, alone or of a density, as `dBm` or
`dBm/Hz`, its linear unit's power degree, 10 of `W` and `W/Hz`, 20 of `V`; of a
spread by ratio of such levels, theirs, as a group's record has their unit ("A
spread by ratio is `greatest_to_least_ratio(...)`, ..."); which the page writes
beside other lines' percentages as "≈ +6.7%", the margin itself still in dB. A
margin in plain dB has no percentage, whatever made its value: `amplitude_db`,
`power_db`, a derived value that names either, a spread by ratio of values in
dB, a geometric statistic or a field that its type declares in dB. It ranks
among the others as an amplitude's, by 20 dB a decade, one fixed convention of
every margin in plain dB, never a guess of its line's. The type of a value in dB
doesn't carry whether its ratio is of amplitudes or of powers, as `power_db(x)`
and `amplitude_db(x)` are both in `dB` by the decibels and ratios proposal's
step 4, and any rule that recovers it answers for some expressions only: a
literal, two words mixed, a table and arithmetic leave values that it can't
tell, so the page would write a percentage beside some lines in dB and not
others by a rule that a reader can't predict. Rejected for it: the ratio read
from the words that make the value, `power_db(...)`, `amplitude_db(...)` or
`to(..., "dBm")`, through plain derived values, a spread's members and a
geometric statistic's argument (`statistic::decibels`, which the view walked
before: a literal beside a word, arithmetic of two values and a table left it
unsaid, so a line's percentage, and the decibels a decade that ranked it, came
and went with its expression's form); the ratio typed through the quantity
crate's arithmetic and recorded on each measurement for the view to read (a
literal, mixed words, tables and arithmetic still leave values that it can't
say, and the crate, the checker, the run and the report would carry a fact that
no value, verdict or margin reads, for the page alone). A line with neither
ranks after those with one, the reports unchanged; a matrix of lines by
conditions as the opening view was rejected, as it buries that verdict in cells
that mean nothing until one knows each line's limit. A line whose limit differs
between its conditions is drawn on its margin, the limit at 0; after layout the
figures are written in the unit of the line before it, so that both stand on one
scale; an expectation of a test left out by `unsimulated` displays as
"unsimulated" with its `BUILD.bazel` reason in its detail and under "What the
results rest on", while one missing from the report for another reason remains
"not checked", neither passed nor failed. The block under test of every view is
the circuit from the block's schematic alone, with its parameters in binary and
its merged requirements, compiled to binary by binary_proto's compiler, so a
limit that reads `layout()` or `process()` has no value of the view's own; the
verification views take the checks' figures for it from their reports. A view
adds no layout of its own: the schematic check reads none of the block's layout
("A spec check before layout reads none of the block's layout, ..."), and
neither does its page before layout alone,
`name_<pdk>_prelayout_verification_view`, which holds no layout viewer's
fragment, so that it builds where the layout doesn't draw, as
`ledare/tests/layout_size_test`'s `_prelayout_actions_test`s hold of `measured`
and of `gapped_pinned`'s variant whose layout can't be drawn; the verification
view after layout of a block with a layout, which shows the results after layout
beside those before it, holds the layout viewer's fragment of its
`name_<pdk>_gds_view` (its `fragment` output group, an action that only a build
that asks for it runs), which a line that reads `layout()` shows under "Layout".
A line whose test the check before layout leaves out, as it needs the drawn
layout, says "after layout" before layout on a page that holds the check after
layout, which judges it, and "needs layout" on a page before layout alone, which
can't tell whether its target has a check after layout (a sweep's variant
without layout has none), and promises none. Such a line, and any other that its
check holds nothing of nor any error of its test, states its expectation's limit
only where the view knows it to be exactly the limit that the runner would
record of it at every condition, and none elsewhere: a missing limit costs the
reader a look at the spec, where a wrong one misleads (results.rs,
`stated_limit`). That is a limit of `at_least`, `at_most`, `between` or `within`
whose bounds each evaluate to one finite value at every condition, made by the
runner's own functions (limits.rs, and recording.rs's `range_limit` and
`band_limit`) under the runner's own unit rules (bounds.rs): a range's upper
bound converted into its lower bound's unit, a band of a kind that its target
takes and a tolerance that the band takes about it, a number's unit "1". None is
stated of what the runner refuses, as an empty range, a negative tolerance or a
guideline held by a lower bound; of a functional check; nor of a bound that
varies with the condition, each key's own or one that the view can't evaluate. A
bound that varies in units of one dimension, as a `sweep(...)` of 500 mV and 1.2
V, is its range in the first's unit, never the first value (fill.rs, `ranged`);
and one that agrees at every condition in two units, as 400 mV and 0.4 V, is no
one figure either, as the runner records it in the unit that the checker types
it in, which the view doesn't hold ("A label is recorded in one unit, ..."). A
limit that holds a guideline (`holds`) is its own bound, which `holds` only
names (signoff.md), and is stated as any other. The line carries the stated
limit's text, written as a measured line's (`limit_text`), and its bounds
(`Line.stated_low`, `stated_high`), from which the page's data writes its limit
in short as a measured line's cells give theirs (results_html.rs,
`limit_words`), the static page puts its unit in the unit's column, and the
summary reads the text, so that a row's two stages read alike in each; beside
the other check's measured line, in that line's unit, where every bound converts
to it finite, else in its own, which the page's data holds to as well
(`shown_unit`). The limit is set once on the line, rather than in each output
from the spec, which would let them differ; and is tested against the runner's
own record of each shape (results_tests.rs, `stated_alike`). Alone, without a
measured line, its prefix is its largest bound's, where a measured line's is its
largest value's. The pages follow the layout viewer's fragment rules
(layout_library.md, "A GDS file is shown by Ledare's unified layout viewer,
..."), and their style and script reach nothing of a view that they hold; each
fixture's picture is the schematic view of its scene alone (schematics.md, "A
view of a scene alone, ..."), of which the page places a copy where it shows the
fixture, a measurement's roles its annotations; a net of a fixture that the
block's port is on is the block's net of the port's name in the page's
`ledare:select`, and what a fixture's view selects lights the roles that bind
it; and a selector names what a page opens with (`--focus`, its hash: `results`,
a line `test/label` and its condition `test/label@3`, `test/label@ss,125` or
`test/label@worst`, `test:<test>` its heading open, `how:test/label` a line
under "How it is measured", and `rest` with "What the results rest on" open).
There is one view, with results or without: the bench and spec browser that
stood behind "Bench and spec" (its Spec and Bench lists, its back and forward, a
section of each test, expectation, fixture, measurement, DC state and activity)
is gone, as the owner found it inconsistent with the results and hard to read,
nearly all of it already in a line's detail. What only it showed moved: a test's
description, its conditions in words and its measures to a "+" on the test's
heading row, which opens them in place (tightest first, where no heading row is,
an "about the test" disclosure in a line's detail); a fixture's description
above its picture under "How it is measured", and each of its elements' values
as one tag of the element on the picture with its role and the operating point's
readings, its expression on hover; the measurements that no line reads and what
sign-off assumes, its DC states, activities and the spec's reasons for declaring
none, to two lists under "What the results rest on". A page without results
(`<block>_<pdk>_bench_view`) is the same table of Line and Limit, its detail
opening on "How it is measured". The browser's selectors name the nearest thing:
`expect:` a line; `measurement:` and `fixture:` the first line in the spec's
order that the measurement or the fixture measures, under "How it is measured";
`state:`, `activity:`, a DC state's or an activity's bare name, in the hash as
in `--focus`, and `overview` `rest`; `list:spec` and `list:bench` `results`.
What the browser showed of a limit is behind "where the limit comes from" in a
line's detail, closed until opened: each bound as written and its value, the
names that it reads, each with its formula and value, and a formula's own
beneath it, down to requirements, parameters and the condition (`Name.names`);
and its files and the nominal supply are a muted line under the header.
Conditions that are a full product of two or more axes are a grid of two, corner
by temperature where both are, each other axis a switch above it that opens at
the line's worst and follows the chosen condition, and "Across conditions" draws
the switches' slice, the other slices faint; other conditions are a list. A
line's tabs stand on a row of their own above all that they switch. Every row of
the table is one line: a test's or a line's name takes the width that the pane
leaves it beside the other columns and a strip of 150 px, shortened in its
middle past it and whole in the detail, as names broken at underscores made rows
of up to four lines; while the pointer is on a shortened name it is written
whole over its cell and as much of the next as it needs, wrapping at the frame's
edge. The revealed name stays out of the table's layout and leaves pointer
events to the cells underneath. The browser's hover text came late and small for
a name that is what the row is about. The results table writes a row's shared
unit once in a muted column after Margin, with an empty heading so it adds only
its cell's padding. The Limit, Worst and Margin cells share that unit only where
their written units match, prefix included. A cell in a different unit keeps it,
and degrees and percent stay with their figures. A functional check leaves the
unit cell empty. A limit that differs between conditions shows its range, "≥
58.5 to 71.2", its statement on hover. _Rejected:_ repeating the unit in every
cell, which gave the names less room on a narrow page. In the spec's order each
test's name heads its lines in a muted row of its own and the table has no Test
column; tightest first, a row is its line's name alone, its test on hover and
after a name that two tests' lines share, and the Test column stands only where
every name fits whole beside it, as measured from the names; where the browser
lays the table out wider than its frame all the same, as bold figures and long
units are wider than their characters' estimate, the names give up what it
lacks, measured, in their middle (table.mjs, `fitTable`). Both the table's and
the pane's widths are followed, including font changes, while height changes
leave the names alone. A strip's forbidden side is a band of 14 px at any width,
its limit that far inside the strip's edge, the values scaled into the room
between; a value past its limit widens its band only as far as it lies, at its
true place. A line of `each({...})` judges its own member: the view carries each
member's key, value and measures (`EachMember`), its label made as the runner
makes it (several.rs, `Expectations::new`), so that its claim, its figure, its
limit, its snapshot and how it is measured are its member's, not guessed from
the label's text. The page orders and picks every worst of a line's conditions
by the report's own rule (ledare/spec/order.rs), which the page's data carries
as each cell's rank (results.rs, `worst_first`): its grid's and its list's
worst, the switches' markers, the strips' worst dot and the kept conditions,
never ranked anew in the script; a margin is the headroom to the bound that
applies, positive inside it. A report's line is of the spec's expectation whose
label it is exactly, a literal's or a declared member's, or of the collection's
pattern that gives it with a key that the collection has, which no file
declares, read as the runner's evaluation reads every kind it reads across, the
spec's formulas in place: a measure's result's collection in the pool's results,
and the layout's coupling into a net in the pool's block under test (results.rs,
`owner`, `collection_keys`), any key, the empty one too, as the runner labels a
member of a map's empty key, and of a population each case's keys only as the
runner reads them, every sample's result there and its keys alike, as it refuses
the case at a missing or errored result or a differing key; a line of none, or
of several, a literal's and a pattern's among them, says so, and why. A test's
conditions are one of each recorded identity on the page, what the report can
tell apart: the corner, the passive corner, the temperature, the supply (as the
report records it, in V) and each axis of the block's own by its name, value and
unit, and the sample, 0 of a test's condition (results.rs,
`condition_identity`). Conditions equal in every field that the runner's
`resolve` sets are one: their calls are the same requests, their results the
same values. A condition that overlapping products state twice is one cell,
stated twice, which its hover text and the detail say, and its calls are named
by its first index in the runner's order (`Condition.indices`); conditions that
differ in a field the report doesn't record, as two supply scales of one voltage
do, are one cell too, never silently: it names what differs (`Condition.alike`),
and their evaluations are listed as several. A line's measurements join their
conditions by identity, in any order and from any shard, as the merge joins
shards dealt round-robin in the order that it is given them; of one condition,
measurements equal in every field the report records are one, as the doubles
that one set of results gives are written whole, and ones that differ, as a
literal label and an `each` member of one label give, are each kept, the cell
the one that the report's own order ranks worst, the rest listed in the detail.
A condition without a measurement of the line is unmeasured, with the report's
error there. A label whose measurements the report keeps without a summary, of
units that don't convert to one another, is still a line: each of its
evaluations in its own unit, with its own limit and verdict on hover and in the
detail, no worst, no rank and no strip, one of several in a cell never called
the worst, failing where any fails (`Line.mixed`); and no figure of the page is
written in a unit that it wasn't converted to (`in_unit`). The view's action
fails on one thing alone, a measurement of no condition of its test, with the
test, the line and the condition named, which no report of the build that made
the view can hold, as a page silently wrong is the worst outcome. _Rejected:_
ordering a line's conditions by margin in the page (its worst contradicts the
report's where relative margins rank otherwise); matching a label by its
pattern's prefix and suffix (another expectation's literal label could be
claimed); a key inferred from the label alone (a stray line claimed a key that
the collection doesn't have); a literal label preferred to a pattern that also
gives it (a guess); identities rounded (1 A and 1.00000000001 A collided, a cell
lost); a spec's repeated condition refused (a spec that the runner accepts
failed its view); a repeated condition's measurements placed by the report's
order (merged shards reverse them, an erred repeat shifts them, and two
evaluations under one label overflow them); a notice on the page of an
incomplete join (a page that is wrong somewhere reads as right elsewhere). The
page takes its natural height, as a document does, unless `--height` fixes one
in which its panes scroll. Nothing that a check's actions read changes, so an
edit of a view reruns no planning, pool or report. _Rejected:_ the block under
test of the check's `dut` program (it waits on the layout's action); the report
written in binary by its action as well (every report would rerun); results read
from `bazel-bin` (a view of what an earlier build left); one target for both
checks (a block without a layout has no check after it, and a view before layout
would wait on one); requirements or reports read by a text-format reader of the
view's own (a second parser of the files); the picture as an image (no net could
be lit by a role); the layout as a link to its own page (the line's detail is
where its reader asks what was measured).

**Each bench and verification view target (`<block>_<pdk>_bench_view`,
`<block>_<pdk>_prelayout_verification_view`, and
`<block>_<pdk>_verification_view`) exposes its view alone in its `fragment`
output group via a separate `LedareBenchViewFragment` action, and each
verification view target exposes a page with saved curves beside figures in its
`saved_curves` output group via `LedareBenchViewSavedCurves` (`--saved-curves`)
and a page without the per-check size budget in its `all_curves` output group
via `LedareBenchViewAllCurves` (`--all-curves`).** Keeping each in a separate
action that runs only when `--output_groups=fragment`,
`--output_groups=saved_curves`, or `--output_groups=all_curves` (or a downstream
target) asks for it leaves the default `LedareBenchView` page action's inputs,
arguments, and outputs untouched, while letting hosts such as
`//ledare/view/tabs:tab_view` compose any block's bench or verification view
alongside its schematic and layout fragments and letting a reader request
`<name>_saved_curves.html` or `<name>_all_curves.html` beside the default page;
on blocks without a layout, the `_verification_view` alias forwards all three
output groups from `_prelayout_verification_view` (writing
`<block>_<pdk>_prelayout_verification_view_fragment.html`,
`<block>_<pdk>_prelayout_verification_view_saved_curves.html`, and
`<block>_<pdk>_prelayout_verification_view_all_curves.html`). No separate output
group is offered for combinations (`fragment` with `saved_curves` or
`all_curves`, or `all_curves` with `saved_curves` — keeping raw saved vectors
for every condition of a long-transient block would inflate the page enormously
while rarely being needed beside type figures), while `--fragment`,
`--saved-curves`, and `--all-curves` combine freely on the `bench_view` command
line. _Rejected:_ adding extra pages as outputs of `LedareBenchView` (would run
them even when only the default standalone page is requested).

**A line of an expectation held at groups of its test's conditions is its
groups, each a place of its own, its identity, its measurement's cell and the
conditions whose calls its members read; its worst is a group's; and the view,
as the spec test's summary, says what it reduces back in words
(proposals/done/spec_reductions.md, step 5).** A line's cells are indexed by its
test's conditions and its worst found by a condition, so a group, which no
condition is, has none of them: the view tells a group's measurement by its mark
before it joins a condition (results.rs), so that the view's action, which fails
on a measurement of none of its test's conditions, takes it, and gives the line
`Line.groups` (`GroupCell`, bench_view.proto), of each expectation that it is
of, every group that the runner plans for it (`spec_runner::report::cases`, the
runner's own), its own place, its expectations those that its records name
(`Group.expectation`), and of the spec the one whose label, or member's, it is,
which a line of no measurement has alone, never a label's words matched to an
expectation, as a label is no expectation's identity, several sharing one as two
bounds of one spread may, so that the line keeps every grouped evaluation of
each and the report's worst and verdict, its worst group the one that the
summary's worst's expectation and conditions name, of a check that runs an
`after_layout` subset those that it runs whole, as the runner's post-layout
cases are, in their order, each its name, as its record says it
(`describe_group_condition`), "ss, vdd 1.98 V, over temperature", "over input",
its cell, ranked among the groups by the report's own order, or of a group that
no measurement is of why, its expectation's error at the group, by the
expectation and the group that the error records (`TestError.expectation`,
`TestError.group_conditions`), never another expectation's at the same
condition, else no measurement, which is missing, as a condition's cell is, an
error of a checked line alone and of a check that left its test out or of an
unsimulated one none, so that a group whose call failed shows with its
diagnostic though no group measured, the page's indices of the test's conditions
whose calls its group and its reductions' members read, directly or through
earlier reductions (`ConditionMember.conditions`), which link it to the
conditions' calls, and its identity, its own conditions by the runner's indices
(`GroupCell.indices`, `Group.conditions`), by which a measurement is of it; and
`Line.worst_group`, the summary's worst's group, set of a line of groups alone,
so that every other line's data keeps its bytes; its condition's cells left
empty and `worst` none, which no group's condition, as of a collapsed passive
corner at the typical one's, sets. The page's data (results_html.rs) gives a
line of groups its groups, `gr`, each its name, its conditions and its cell as a
condition's is written, its worst group, `wg`, and what it reduces, `rd`, and no
other line any of them, so that every view of no such line keeps its bytes; the
page (js/model.mjs) reads a line of groups as no condition's cells, its `worst`
none and its worst group apart, so that what draws a line by its conditions
draws none of it, while its row, its readout and its limit read its worst group,
a two-sided limit that differs by group "by group", its strip draws a dot a
group, of no id, which says itself on hover and chooses nothing, and its pane
says what it reduces and each group, its value, its margin and the conditions of
the calls that it reads, or of an expectation that reads no measure, as a
reduction of `condition().temperature` reads no call, the conditions that it
reads; a group or condition whose cell erred errs its line, with its name and
why, in its row, the text summary, the page's fallback and the tightness ranking
alike, though no group or condition measured (results.rs, `cell_erred`,
`erred_groups`, `erred_conditions`), and the summary's headline counts a line as
passing as its own verdict says, so that a line that a group's error, a
condition expectation's error, or its test's error errs is no pass there either;
and an error that records a label (`Problem.label`, the page's data's error's
fourth field), an expectation's own error at a condition or group or a label's
that the run refused for its measurements of two kinds, is no line's test error
(results.rs, `line_errors`): a group's stands in its own group's cell alone, and
in no condition's cell, as a group's condition, as of a collapsed passive
corner, may read as one of the test's; a condition-level expectation's error
stands in its own expectation's condition cell alone by `TestError.expectation`
(preserving error precedence when two expectations share one label, while keys
of `each(...)` that measured cleanly keep their measurement); and a refused
label's errs its own line alone (`Line.refused`), as its verdict in its row, the
summary, the fallback, the ranking and the headline. The page's error list
(`js/table.mjs`, `problemsOf`) and the text summary (`summary.rs`) display
`test/label` for labelled errors that carry a condition, while condition-less
mixed-unit refusals keep `test` because their message already names
`test/label`. A row's identity is the expectation that it is of, by its
position, and of `each(...)` its key, everywhere, and a label serves display
alone: its rows are built of the report's labels each with the expectations that
it is of, of a group's measurements those that their records name
(`Group.expectation`, `Group.key`), run-time keys too, and of a measurement at a
condition the expectation held at each condition whose label, a member's or a
pattern's with the collection's keys, it is (`owner`), never one held at groups,
which is a row's by its records alone; a row of the report's label has its
summary and its measurements at conditions, and an expectation that no row is of
has its placeholder, of one that erred by itself (at a group or at a condition)
a row of each of its declared keys, or of the collection's keys where the view
has them and they are any, else its template's, which its errors err, of none of
another row's measurements; and of `each(...)` that erred, at a group of its
own, at a condition of its own, or its test condition-wide, whose keys rows are
of, a row of each of its keys after the last that a row is of, as the run
records its keys in their order, keeps those before the one whose record raised,
a statistic whose samples don't spread among them, and records none after it, so
that no key of it is missing from the page while its error is, nor from the
headline's count. A row whose label another row of its test has, in either
check, or whose label's rows in the two checks are of different expectations,
has an id (`Line.row`, the page's `r`), of its expectations' positions and keys,
so that one row has one id in both checks, by which their lines pair
(`same_row`), and two rows of one label never pair, begun with more `#`s than
any of the test's lines' labels begins with (`id_prefix`), as a key that only
the run knows may begin one with `#`; and an expectation whose label another of
its test has a key of its position (`Line.expectation`, the page's expectations'
key, its label to show, `lb`), and a row of a view without results whose label
another has an id of its position (`bench_rows`), each begun with `#`, which no
label holds ("An expectation's label is ASCII letters, ..."), so that no label
is one; the server alone makes a row's identity, which everything else reads: a
line carries its row's id (`Line.row`, the page's `r`), and of a view without
results, where its expectations' keys in a map's order would say other names or
another order, the page's data lists the rows, their names and order
(`bench_rows`, the page's `br`); the page's rows, lookups, pairing and
selection, the command line's selectors, `@worst` too, and a row's limit
account, named by its row's name or its expectation's key and found so, a row's
name first (`limit_names`, `limitOfRow`), name a row by its id, else its label
(`rowKey`, `row_name`), and none computes an id of its own; an expectation's key
that is no label, `#` and its position, names its limit's account apart from the
rows' names (`data-limit-of`, `data-limit`), as a key that only the run knows
may name a row `#0`, and a key that is its label names its own row's; a
measurement's readers' links, of a test whose expectations share a label or some
of whose rows have ids, or of which one reads the measure in its limit alone
(`Expectation.limit_only`), a link that no view made before, name each reading
expectation's first row that reads the measure, a member of `each(...)` reading
its own measures, of the checks' rows with their owners as the server made them,
else its first row that the checks hold, else its bench row (`Reader.rows`,
`reader_rows`), as its label names no one row, and of any other test its label,
which names its row, or of a template none, as before; an expectation reads, and
so a measurement's reader links, each measure that its value, its entries or its
limit's bounds read, through derived values too, each member of `each(...)` its
own value's and its limit's (`Expectation.measures`), as a floor of a spread
derived from a measure reads the measure; a row's disclosure says its test and
its label, never its id. No label holds a selector's delimiters, but a key that
only the run knows, of a result's map or a repeated named message's name, may
put any character in a row's name, so a row's name in a selector or a key writes
percent-encoded, as `encodeURIComponent` does, each `%`, `/`, `@` and `:` of it
and each whitespace or control character, which a selector's ends are trimmed of
(`escape`, `escapeName`); a test's, a measurement's and a fixture's names are
the format's, written as they are. A selector is trimmed as the script's
`trim()` trims, split at its delimiters as written, a leading `#`, its prefix's
`:`, its line's `/` and its condition's `@`, then its row's name and its
condition percent-decoded as `decodeURIComponent` does, a malformed part as
written; a condition is its index, digits alone, or words split at `,`, trimmed
and in small letters, a temperature a number (digits, signed, a point and an
exponent, and nothing else) and `°c`, `c`, `°` or nothing after it, a supply's
scale a number and `x`; alike on the command line and the page
(`select::resolve`, `selectors.mjs` `resolve`, tested on one view's selectors in
both, `select_parity_test.mjs`). *Rejected:* decoding a selector whole before
splitting it, as the page did, as a key's `@` then reads as a condition; an
escape of every name, which the label rule made needless. A row that erred, at a
condition or at a group, is checked and failed, in its verdict and in the
headline, as the page shows it; and every refusal of a label, of two units or of
two kinds, errs the report's row of its label alone. Labels serve display, the
report's own key of a summary and its measurements, and a line of conditions'
identity, `owner`'s. What a line of several expectations reduces is said of each
grouping by its own count, or of several "several groupings: ...", in the view
and in the spec test's summary alike, each as its expectation's records say it.
The text summary, the page's fallback and the tightness ranking read a line of
groups' worst group's cell and name by the same rule as a condition's
(results.rs, `worst_of`, `line_cells`), the fallback the worst group's name
beside the line's, a limit that differs by group the worst group's, said to be
that, "limit by group, ≤ 5.94 uA at the worst", and a line of groups is judged
by margin where its groups' measurements record no relative margin, as a line of
conditions is by its conditions'. What it reduces is said back in words
(reading::words, `describe_group`), by its group's record: the axes that it
keeps and its groups' count, "at each corner and supply (15 groups)", "of the
whole test (1 group)", then each reduction that the expectation reads itself,
those that no member reads, "spread, the peak-to-peak over 3 points of
temperature", and of a reduction of earlier reductions the earlier one of its
first member, one level, "widest, the greatest over 2 points of corner, of
spread, the peak-to-peak over 2 points of supply"; the view counts the groups
that the runner plans, and the spec test's summary, which reads the report
alone, those that it measured, each in place of its conditions' count. An
expectation's value as the view writes it keeps a reduction's `over` and `per`.
framework_tests' spec_view_blocks_test holds a group's measurement to the place
of its line's groups of its identity and its summary's worst to the line's worst
group. *Rejected:* a group's value in each of its conditions' cells (a reader
would take a condition's cell for the group's, as the proposal's "What a report
keeps" refuses, and the report's order would rank a group once a condition); a
line's cells indexed by its groups (what draws a line by its conditions, its
grid, its strip and its values across them, would name a group by a condition);
the argument's expression in the words (the report records the reduction and its
derived value's name, not the expression, and the line's claim writes it).

**The verification view draws a statistic's samples that the run computed it
from, which the runner gives of the one function that its statistic takes them
of (`Evaluation::samples`, of `Reading::sample_figures`), at one of its test's
conditions or at a group of them; a line held at groups draws each group's own,
bound to its group's cell (proposals/done/spec_reductions.md, step 6).** A
statistic of a reduction of each sample, the mirror bank's
`3 * sigma(drift_outa)`, is computed of each sample's reduction over its group's
conditions, the samples paired by their numbers ("A statistic reads a derived
value of each sample, ..."), which the view's own reading of a line's samples
didn't do: it decoded each sample's result and evaluated the statistic's
argument itself, handing the runner only plain derived values
(`Evaluation::derived`), found no Monte Carlo measure named in `drift_outa` and
drew nothing. So the runner's statistic takes its figures from `sample_figures`,
and `Evaluation::samples` gives them, its literal formulas read as their
literals as an expression's statistic reads them, at a condition or at a group
(`SampledAt`), the group's case read at its first condition as
`Evaluation::group` reads it, so that what the view draws and what the run
computed can't differ. The view's line of groups (`samples::group_samples`)
takes each group's figures there, of the statistic of the expectation that the
group is of, of `each({...})` its key's entry (`statistic::line_statistic`), and
draws them by the rules that it draws a condition's by (results.rs,
`drawn_unit`, `drawn_values`, `moments`): an entry a group (`Samples.group`),
its marks its group's cell's and its axis its own measurement's
(`Sampled.axis`); its Samples tab draws each group's histogram under the group's
name. Every entry names its line's row as the line does (`Samples.row`, which
`assign_rows` gives with `Line.row`), and the page's data finds its line, its
unit and its cell by that row, and keys it by the row's key as the page names
the row (`select::line_key`, the script's `rowKey`), at its condition or at
`g<n>`, which no condition's key is: a line of groups and a line of conditions
that share a label are two rows, each of its own samples, and after layout a
line of groups' figures and samples are both written in its row's unit before
layout, its marks on its samples' axis. A geometric statistic's samples and
their geometric mean change prefix with its line's unit and their geometric
sigma, a factor, doesn't, at a condition as at a group, as the page's data keeps
it. The view reads a group's samples again only where the run measured the
group; where that reading fails, as of a figure that only the check's pool's
block under test gives, it says so in a note of its own (`Samples.note`), never
as the run's error. Of a group that the run failed it shows the error that the
report recorded there (`Samples.error`) and reads nothing again: the run stops
`each({...})` at the first key that fails, so a later key's own reading would
say what the run never said, or draw what it never computed. A sample that
doesn't convert to the drawn unit, or isn't finite in it, is a note and never a
value drawn. A page of no such line keeps the bytes of its markup and its data,
the script that every page inlines changing, but for a line at conditions of a
geometric statistic whose samples change prefix, whose sigma is now the factor,
a row whose label another row shares or whose name has a character that a row's
key escapes, whose samples are now keyed by its row's key, which the page looks
up, and a row of a key of `each(...)` after one whose record raised, which now
stands. A line at conditions keeps the view's own reading (results.rs,
`samples`), for its output would change: of a sample whose call failed, the run
records the call's id and why, `mismatch/0/gains/1: ValueError: diverged`
(`Evaluation::test`, before any expectation), the view writes
`sample 1: ValueError: diverged`, and `Evaluation::samples` would say it at the
statistic's place, `test.spec:12:5: mismatch/0/gains/1: ValueError: diverged`,
words of a reading that the run records nowhere; of a measure read beside the
population the view writes `n: nominal failed`; what the view can't evaluate, as
layout or process data that it doesn't carry, is a note where
`Evaluation::samples` would give an error; and the members of `worst(...)` and
the keys of `each(...)` across a collection, which the view finds of each
sample's crossing, would need the runner's crossing (`crossing_figures_with`) at
a key. *Rejected:* the view's own reading extended to pair samples across a
group's conditions (a third copy of the grouping rules, beside the checker's
`axes` and `reduced_over` and the runner's `groups.rs` and `Evaluation::group`,
and a second of how a statistic takes its samples, which could draw other
samples than the estimate's); the samples recorded in the report (every report
would grow by each statistic's samples at each condition and group, for a view
that reads the same extractions as the run, and the record of a reduction of
each sample keeps no sample's value by step 6).

**A line's figures are its type's (`show`) and its calls' saved curves, within a
budget, each limit, reference line and marker on the axes of the panel that it
is drawn in; by default a page omits saved curves of every call whose type draws
a figure, and says so.** A line's "Curve" tab shows the figure that the line's
type shows of each condition (see "A measurement type shows the figure that it
judges, ..."), with the line's limit where it judges a placed field path as it
is, never converted to dB, bare, by one constant member of a collection
(`response.absolute_error[0]`, `response.outputs["outa"].settling[1]`), or
across a placed collection (or a list slice of one) with `each(...)` or
`worst(...)` (drawing a collection member's marker only when that member's line,
or for `worst(...)` the condition's judged member, is open; and where a panel's
curves carry `Curve.collection` (and optional `Curve.more_collections`) and
`Curve.key` matching the open line's collection and member, drawing that
member's curve as chosen with hover readout priority, other curves on that panel
in the quiet plain role, and other conditions' and the other stage's curves
filtered to that member, or leaving all quiet with no readout and a note when
the judged member's curve is missing), and "Saved vectors" what its calls'
simulations saved (the view's `curves`, of each pool's last plan and results,
which the view's actions alone take): each analysis that swept something, its
plot's vectors, those that the measurement's roles name first, which know
nothing of the type, so draw no limit and no reading. Of a simulation that reads
a voltage at a device's terminal or an instance's port
(proposals/done/names_and_terminals.md, step 5), the view adds a series of its
own beside the plot's, the weighted mean of the reading's nodes' vectors, of
each part apart, under a key of its own, `mean:` and the label of the reading's
path, `mean:v(DUT/MNAP1.g)`, which no saved vector's label is, as a label starts
with its quantity, so that a saved node of the same label, a dotted name that an
extraction keeps on one piece of a split net, doesn't shadow it, the tab
choosing a series by its key and naming it by the label in every option, heading
and note, never by its key, and of a reading of no mean's words whose label a
saved vector has, as `its reading` (tab_curve.mjs, `vectorName`), and the
reading's binding, its key, its label, its mean in words and each node's label
with its weight (`AnalysisCurve.readings`, `analysis.r`; curves.rs,
`reading_key` and `read_of`), a node of weight 0 left out of it, as its product
of a negative value, -0.0, an AC curve's phase would read as 180°; a reading
whose nodes are all on the ground, or that weighs none elsewhere, is zeros,
complex of a complex plot, so that an AC analysis draws its magnitude and phase
as any vector's. A probe's role names the mean and its nodes (tab_curve.mjs,
`roleVectors`), which the tab offers in the plots' order as any role's vectors,
the mean moved ahead of the first of its nodes and no further, so that a
measurement's other vectors keep the places, and the tab its first vector, that
they had before readings; a reading that no role names, as a type's own, is
shown after them, apart from the saved vectors, under "Read at a terminal or a
port", as the solver saved no curve of it, the groups showing the choices alone:
where no role names a vector of the plots, the tab opens on the first in the
plots' order, as it did before readings. A reading's binding can differ between
two measurements of a line and between the stages, before layout on the ground
alone and after it half a saved node, so the tab reads each curve that it draws
of its own binding (`bindingIn`): an analysis's heading says what mean it is,
"v(DUT/M1.g), mean of 2 fingers", an option the mean that every binding says,
and the caption (`curveWords`, `described`) what each curve drawn is, the chosen
condition's, solid, the other check's at it, dashed, and the line's other
conditions', faint, each of its own stage's and condition's binding, of the one
list of curves that the panels draw and the legend names (`figures`), so that a
curve that no panel draws, of a condition whose curves the page's budget trimmed
or of an analysis of the other stage that saves none of the figure's parts, is
neither described nor named, in one description where every curve's words are
alike, else in a description of each set of curves alike, named by their
condition and stage as the legend names them, the faint ones in the legend's
words, and one caption under the figures where every analysis's descriptions are
alike, else each analysis's under its own figure; each description chosen by the
binding whatever its mean's words, which are empty of one node before layout,
that the view summed it of its nodes' saved curves, of a binding partly on the
ground that it counted the ground 0 V and the ground's share of its nodes and of
the weight, more than 99.9% where three digits would round a share beside a
saved node to 100%, so that half a saved node's curve doesn't read as the node's
whole, or, where the ground carries all of the weight, that it is a constant 0
V, each of the binding's terms of a weight above 0 alone, as a node of weight 0,
which a pin's point at a segment's end has and the compile program keeps, adds
nothing to the curve, where a saved vector's says that it is the curve as saved;
the mean's words title it alone. The solvers' plots stay as they are, and the
page's mean is of the same arithmetic as a type's (decisions on the probe's
result, above). A probe of a terminal or a port is lit and read where the
block's views select or show the net that it is on before layout (`Role.on`,
fill.rs's `reading_net`, by the reading's walk of the block's circuit), its port
`a` or its net inside an instance `XBUF.mid`, as a net's probe is of its own net
(selectors.mjs's `binds`, tab_schematic's `readNets`), and a fixture's view tags
the block under test with its path, as any probe's; a terminal joined by a dot
would name a net that isn't there. *Rejected:* the mean computed in the page of
its nodes' curves (they reach the page thinned and quantized, an AC vector as
its magnitude and phase apart, of which no mean is the mean of the vectors); one
caption of the first binding that the tab finds (it said that a reading on the
ground alone in one measurement is a constant 0 V under another's curve, which a
saved node moves), or of the chosen stage's alone (it said that `DUT/X1.r`, on
the ground alone before layout, is a constant 0 V beside the dashed curve after
layout, half a saved node); a description of each analysis that holds the
reading (it described a dashed transient that an AC figure doesn't draw, and
named the line's other conditions under a legend of the conditions whose curves
the page keeps); opening on the first of the grouped choices (a reading that a
type appends after `v(out)` would open in its place); a reading that no role
names among the saved vectors, by its key (the solver saved none of it, and its
key, `mean:v(DUT/M1.g)`, is the page's own). By default a page keeps saved
curves only of calls whose type draws no figure (or a figure with no panels);
`--saved-curves` (and a verification view target's `saved_curves` output group)
keeps both. Where a call has a figure and its saved analyses were omitted on
purpose (recorded per call in `cv.om`, distinct from calls that saved no vectors
and from conditions dropped by `curves::BUDGET`), the "Figure | Saved vectors"
switch stays and choosing "Saved vectors" shows one short sentence saying that
the saved vectors were omitted to keep the page small and that the page can be
built with them, with no command, target label or flag name (the program cannot
reliably know how it was run); calls that saved no vectors get neither switch
nor note. The former byte limit (`html::size_target`) counted the script and
styles, so growth of the script removed saved curves silently without letting a
reader know they existed. _Rejected:_ a larger size limit (still drops curves
silently as the script or a block grows); a limit that does not count the script
(still a silent cutoff between blocks); always carrying both (inflates every
default page with raw vectors rarely needed beside the type's figure). A check's
saved curves and its types' figures keep every condition's so long as what the
page embeds for the check (figures, favoured per-member samples, operating
points, and embedded saved curves plus the small `cv.om` omission record) stays
at or below 2 MB (`curves::BUDGET`), keeping default pages to a few megabytes
instead of tens or hundreds on long-transient blocks (the Miller OTA's 45
conditions keep all theirs, about 1.8 MB a check, its page 1.75 MB). Calls whose
saved vectors the page omits (those with a non-panel-less figure when
`--saved-curves` is not given) cost the budget only what the page embeds for
them — their figure, their share of the operating points, and their `cv.om`
omission record — and check only the `.raw` plot headers without decoding or
thinning dropped vectors; with `--saved-curves`, saved vectors are embedded and
charged against `curves::BUDGET` at their embedded JSON/base64 byte size
(base64-encoded series and axes plus their call, analysis, and series JSON
metadata, and each reading's binding, its series' key and its label both,
matching `results_html`; curves.rs, `call_embedded_size`). `--all-curves` (and a
verification view target's `all_curves` output group) lifts that threshold so
every condition keeps its curves, figures, operating points, and per-member
samples when a reader asks for them, independently of `--saved-curves` (with or
without `--saved-curves`, nothing is trimmed). Once a check's embedded data
passes 2 MB, it trims non-favoured conditions and keeps curves and figures only
for each line's favoured conditions (whatever their combined size — 2 MB is the
trimming threshold, not a hard cap, so a check's favoured conditions alone can
pass 2 MB): its worst before and after layout, the nominal one, the worst
measured cell of every grid slice (matching the condition grid's `◂` mark, by
the report's order), and of every value of every varied axis (corner, passive
corner, temperature, supply, and swept parameters) its worst by the report's
order, so that every grid slice's worst and each corner, temperature, supply,
and swept parameter value is seen at its worst. Rust (`curves::grid_layout`)
decides each test's grid and switch axes once and embeds `g: [rows, cols]` in
the page JSON for the condition grid (`js/conditions.mjs`) and the Across tab
(`js/tab_across.mjs`), so the trimming rule and the view cannot disagree (and
the reader cannot transpose the grid's axes). Rust also embeds the exact
per-call list of calls trimmed for size (`Curves.dropped` / `cv.dr`, keyed by
`"<test>/<measure>": [condition, ...]`, mirroring `cv.om`), excluding calls
whose saved vectors were merely omitted in favour of a kept figure, failed
simulations, and error-only figure entries; every budget-dropped claim on the
page (figure notice, saved-vectors notice, switch presence, and cell tooltip in
grid and list modes) rests solely on `cv.dr` (for a multi-measure line, a
condition counts as trimmed when at least one of its curve measures is in
`cv.dr` and none has saved curves or a drawn figure to show there, and when
another measure failed the notice still shows the failure rather than only "left
out"), so a failed call shows the cell's own error and a call missing for
another reason keeps the unbudgeted wording. A condition without curves is still
chosen, and conditions without curves are dimmed (`.nk`) in both grid cells and
list rows: above its fallback figure (and in the Saved vectors view), the Curve
tab states that the condition's curves were left out because the check's data
passes the threshold (`cv.bg` from `curves::BUDGET`), names which condition's
figure supplies the fallback axes and reference lines, and places the full
kept-conditions rule (`cv.note`), a sentence that the page can be built with
every condition's curves (with no command, flag, or label), and the dimming hint
("In the grid" or "In the list" to match the condition view) behind a "more"
disclosure; kept saved-vectors curves do not repeat the budget `cv.note` under
"how this is read" (keeping only non-budget notes such as a pool decode error);
the check's "What the results rest on" panel carries the reason and full rule,
and each dropped condition's cell tooltip states the short threshold reason,
while the fallback figure draws the kept conditions faint and still draws the
chosen condition's limit, of a line that judges its field as it is, wherever its
dropped figure's shared place (`dropped_figure_places` / `fg.dp`) matches the
fallback panel's axis by label, unit and scale (converted where only a prefix
differs); of a line that converts its field to dB, no figure draws a limit ("A
measurement type shows the figure that it judges, ..."). A figure's caption is
its type's sentence; which curves are drawn how is a row of swatches under it,
and what an operating point is stands once, behind "About these values". A
family of more than four faint curves is drawn in a group whose opacity caps
what they add up to where they overlap, each curve fainter as they grow many, as
the Miller OTA's 44 others at .32 each stacked to the ink's full strength. A
statistic's histogram stays in the unit of the statistic's samples (converting
only by a positive linear scale to the line's unit, never through a logarithm,
which would falsify the mean and make sigma infinite), and draws the report's
estimate, bound and limit only where the line's figures stand on the samples'
axis, as the run records its statistic (`Sampled.axis`, of the one definition's
steps, "A statistic's arithmetic is defined once, ..."): of a mean, converted or
not, where they are, of the absolute value of a mean either side of 0, of a
spread, scaled or divided by a number, multiplied or divided by a quantity of no
dimension, converted or its absolute value, either side of the samples' mean,
each limit that the line has, lower and upper, converting marks back from a
level or difference unit where that is exact; of a geometric statistic, by the
decibels and ratios proposal's step 7, its samples on a logarithmic axis, binned
in equal steps of their logarithms, or of samples in dB or levels in equal steps
of dB, in the first's unit (`Samples.geometric`, page data `g`), with their
geometric mean and, of a bare `geometric_mean(x)`, its estimate, bound and limit
where they are, of `geometric_sigma(x)` and `geometric_sigma(x) ** k` each a
factor either side of the geometric mean by ratio, over and times it, or less
and plus it in dB, which no prefix of the samples' scales, its figures
"geometric mean" and "geometric σ", the samples' logarithms' moments
(`geometric_moments`), as the view's arithmetic moments and intervals by
difference stay `mean`'s and `sigma`'s; of any other form or unconvertible unit,
the raw distribution and the figures beside it, with a sentence of why no line
is drawn; and its "how this is read" states the form's mapping. A member's line
of `each(...)` across a collection samples its own key's element, by the
runner's crossing of the collection (`member_path`), and a line of `worst(...)`
over a statistic samples at each condition the element that the report judged
(`Measurement.every.key`, `key_path`), naming that member on the Samples tab, or
shows no samples where the report gives no key. When the report also holds
`Measurement.every.members`, the Samples tab shows a spread figure above the
histogram whenever the cell is not merged (even when reading the judged member's
samples fails, in which case the failure appears where the histogram would be
while readable members stay inspectable): every finite member's bound and
estimate as discrete point series (never joined), the line's limit with its
forbidden side, the judged member marked (ringed when finite, else a vertical
line), whole-number keys at their numbers spanning every member and named keys
at equal steps with their names as tick labels (with an empty map key displayed
as `[]` while keeping `""` for selection). Non-finite members are noted under
the spread, reflected in the heading count when omitted from plotting, and stay
selectable on the axis and in the table to inspect their report figures and
samples; the core refuses a statistic that isn't finite since the decibels and
ratios proposal's step 8 ("An expression of a Monte Carlo statistic is the
estimate's arithmetic, ..."), so a report records none, and the view keeps
drawing one of an older report, which its samples fixture no longer makes.
Clicking a member on the spread or choosing one in the keyboard-accessible
native `<select>` in the figures table's `member` row (with the judged member
marked `(judged)`) switches the histogram, its marks, its sentence and the
figures table to that member, marking the chosen member with a vertical line
(and an accent ring where it has a finite value) distinct from the judged mark,
with a click on the judged member, choosing it in the select, or a reset button
returning to it; the chosen member lives in the Alpine component's per-line
detail state, not in the URL hash, like `tab`, `vec` and `dev`. Per-member
bounds, estimates and non-judged samples are packed in page JSON as
little-endian float64 base64 (or constant runs `["c", value, count]`), and the
judged member's histogram marks use its packed float64 values too (with the
cell's values as fallback where a report has no members) so every figure and
histogram mark matches the report without losing digits on small spreads over a
DC offset; plain `worst(...)` lines omit them because their Curve tab already
shows their spread; non-judged member samples share `curves::BUDGET` (2 MB a
check), keeping the judged member's samples at every condition and all members'
on each line's favoured conditions past the budget, with the tab saying so where
a member's samples were dropped. Report marks are never removed from the
histogram; one centered bar at the mean is drawn only when all samples are equal
(noted as equal) or cannot be binned visibly on the axis that the marks and
limit give (noted as all samples lying within their span of the mean). Where a
cell merges several runner conditions that the report records alike
(`Condition.indices` holds more than one), the Samples tab shows only a plain
sentence of why; where the view cannot evaluate a member's samples expression,
it shows no histogram or sample statistics (keeping the spread and report
figures where `every.members` is present), never another condition's samples or
a runner error that reads as a fault of the spec. A limit of a line that judges
its field as it is is converted against the axis of each panel and side that its
own call's figure places its field on, and drawn in each, where the units place
it; of a line that converts its field to dB, none is drawn ("A measurement type
shows the figure that it judges, ..."); another call's figure is overlaid only
where it has the same panels with the same axes in the same roles, each axis by
its label, unit and scale, converted where only a prefix differs, the rest left
out, which the figure says; both domains take everything drawn: the chosen
curve, the faint ones, the other stage's dashed, the overlaid, and every finite
limit, reference line and marker. A figure's continuous curve is thinned to at
most 120 points (`figures.rs`); when its panel states an opening range (`open_x`
and/or `open_y`) narrower than the curve on the panel's drawn scales, a second
pass of the same refinement (`refine_along`) adds up to 120 points, largest
errors first, comparing the kept line with the real curve in both directions
over the opening window (the real curve's visible parts against the shortcut,
and the shortcut's visible parts against the real curve), scaled to the opening
window's own spans (refining down to 0.2 % when only `open_y` narrows, keeping
an already-qualifying shared stride untouched, and adding arc-length detail when
`open_x` narrows) while whole-range, gap, and marker-pin precision stay intact.
Inside an opening range the drawn curve is within 1 % of the opening's span of
the real one, or within the encoding's step (one part in 65534 of the curve's
whole range in y, and one part in 65534 of the curve's whole x range — or of the
opening x range inside a narrower `open_x` via the split grid — in x) where that
is larger, and only while the 120-point refinement allowance lasts; at the
1024-times opening zoom limit the split uint16 grid keeps the x step at 1/65534
of the opening span (~0.06 px even at 4000 px width), at 64-times manual zoom
the whole-range uint16 step is 1/1024 of the visible width, and on an opening of
1/50 of the y swing the uint16 step is about 0.08 % of the opening's span. Each
continuous curve's abscissa array in `fg.ax` is quantized to uint16 (`0..65534`,
`65535` a gap) on its axis's drawn scale (`["q", lo, hi, b64]` linear,
`["ql", log_lo, log_hi, b64]` in `log10`, `["c", val, count]` when constant or
all gaps), splitting onto a separate uint16 grid inside a narrower `open_x`
(`["qs"|"qsl", lo, hi, olo, ohi, start, count, b64]`) with boundary monotonicity
guards whenever the inside samples form one contiguous run (falling back to
exact float32 for multi-crossing non-monotonic curves); endpoints are normalised
within `1e-11` of span so float64 subtraction noise does not defeat
deduplication, while discrete point series (`CurveKind.POINTS`) are unthinned
and stay exact float32 bare strings. Within one call, continuous monotonic
gap-free curves longer than 120 points that share
`(log_x, open_x, normalised x span, direction)` — other than groups where every
curve already qualifies for an even shared stride — are thinned jointly by
greedy minimax worst deviation on their shared raw x (or union x when adaptive
timesteps differ across cycles, capping `m * union_len` at 262,144 cells before
allocating the interpolated matrix so pathological adaptive groups fall back to
same-raw-x subgroups and then individual grids), refining past 120 points (up to
`2m/(m+1)` times 120 points per pass, whole and `open_x`) where needed to hold
every curve within 0.1 % of its whole and opening spans (or its own decoded
individual thinning error where larger) and 0.05 % peak clipping, judged on the
decoded polyline after x and y quantisation (both own grids — falling back to
float32 abscissae or `"f"` ordinates when quantisation itself exceeds the guard
— and shared groups, falling back to same-raw-x subgroups or individual grids
whenever tolerance or encoded byte payoff over individual grids is not met);
every marker-pinned sample (including common markers, on both own-grid and
shared curves) whose decoded curve diverges past `8e-6` of its effective drawn y
span (~0.20 px vertically on a 400 px panel at 64x zoom, just above half a
uint16 step) carries exact float64 `extras` placed by grid slot so every marker
sits on its curve at maximum zoom. Each curve's quantized y quantizes on the
panel's drawn scale (linear `"q"`/`"qd"`, or `log10` `"ql"`/`"qdl"` on a
logarithmic y axis so multi-decade curves keep full resolution and positive
samples never decode to zero), choosing whichever of raw uint16 or signed
zigzag-delta unsigned LEB128 (gap sentinel `131069`) is shorter after base64,
cleaning bounds strictly outward (within `1e-9` of span for y and `1e-11` for x,
never crossing a sample or making a log bound non-positive), and repeated curve
metadata (`fg.cm`), marker specs (`fg.ms`), and panel reference lists (`fg.rf`)
are deduplicated once per check (empty `m` and `r` omitted). Any value that its
axis cannot draw (non-finite, or non-positive on a logarithmic x or y axis) is a
gap for thinning, the stride test, pins, and encoding. An evenly spaced sweep
with no gaps on the panel's scales keeps its shared stride across conditions
whenever every dropped point stands within 1 % of the curve's drawable y span of
the straight line between its two kept neighbours (measured on the panel's drawn
scales: in log x on a logarithmic x axis and log y on a logarithmic y axis), and
carries the curve's marker-pinned samples (`marker_pins`) — including any that
the stride kept — as extra `(uint16 slot, float64 x, float64 y)` records beside
the curve (18 bytes each, packed base64 in a trailing single-element array),
where even `slot = 2 * k` replaces grid point `k` and odd `slot = 2 * k + 1`
inserts between grid points `k` and `k + 1` in sweep order. Placing extras by
grid position avoids comparing abscissae against the quantized grid, so it works
alike on ascending, descending, and fine high-offset sweeps and cannot drop or
reorder grid samples. Thus the two samples either side of a marker (or the
sample at it) are drawn at full precision whatever the curve's quantization,
while the rest of the curve keeps its quantized grid. Adding extras leaves a
curve's grid and the shared abscissa table unchanged, a curve with no matching
markers in range omits the trailing array, and the extras exceed the 120-point
budget by at most two points per marker in range (a handful of points against
the shared grids); on logarithmic axes, thinning itself changed — non-positive
values are gaps and a log-y stride checks error in log y — which can change a
curve's kept points and abscissa table where those apply. A keyed curve (naming
`collection` and `key`) pins only markers of its own collection and member
(matched via `path_crosses_collection` and equal `key`) plus markers that name
no member, on both the stride and `along`; an unkeyed curve pins every marker of
the panel. Because a marker is exact and the page zooms up to 64 times, a 1 %
stride chord can sit many pixels off its marker (on the mirror bank, gf180mcuD
before layout, `output_range/compliance_outa` at condition 18 marked (0.18638 V,
0.975 A/A) while the thinned curve read 0.97235 A/A, 20 pixels off at full
zoom). Else `along` keeps both ends, the curve's samples either side of each
matching marker's x (or the sample at it), a non-finite sample in each gap
between finite runs where they all fit the 120 points after the pins, else a
separating non-finite sample wherever two adjacent kept points would join across
missing data, so thinning bridges no missing interval, the extremes of equal
stretches along the curve's length, and whichever dropped points stand farthest
from the kept polyline so narrow peaks and sharp corners survive; a gap is kept
before a pin, so a pin that does not fit the 120 points with the gap samples
beside it is dropped. A point that had no drawable value stays a gap through
thinning, the encoding (uint16's 65535) and the drawing. _Rejected:_ the
report's figures on the axis of any statistic (a 3 mV limit of
`mean(x) - q("5 mV")` belongs at 8 mV of x); one axis unit of a field for every
call (a 10 ns limit drawn as 1e-8 on an axis in ns); a limit by its field alone
(a field placed on two panels took the first one's unit); axes compared by unit
alone (two panels of one unit with their axes swapped overlaid); a domain of the
chosen curves alone (a failing threshold, or the other stage's wider curve, past
the frame); an even stride for every even sweep (the buffer's gain peak of 104.8
V/V was drawn at 35 V/V); an extreme-only fallback test for the even stride (a
monotone step two samples wide kept the stride and put the buffer's threshold
marker at 1.815 V over a curve drawn at 1.096 V); the shared stride without
marker pins (staying within 1 % of the span still left the mirror bank's
compliance marker 20 pixels off the curve at 64x zoom); falling back to `along`
with each curve's own abscissae whenever a marker is in range (the Miller OTA's
900 Bode curves share a few grids, and separate abscissae would add hundreds of
kB against the page budget); float32 extra abscissae (degrades alignment on
high-offset sweeps and cannot preserve an exact curve endpoint at a marker);
placing extras by comparing abscissae against the float32 grid (discards
distinct samples that round to the same float32 abscissa and misorders sweeps
finer than float32); omitting kept stride neighbours from extras (leaves a
marker between a double extra and a linearly quantized stride point far off a
multi-decade logarithmic y curve); a gap encoded as the minimum (a false dip); a
separate tab for a `worst(...)` statistic's spread (splits clicking a member
from seeing its histogram and figures); float32 or quantized uint16 for
per-member samples (loses precision on small spreads over a DC offset and drifts
from the report's estimate); encoding arbitrary member keys in the URL hash
(complicates `#test/line@condition` and mirrors no other per-tab choice);
snapping x to uint16 and re-interpolating y from the original curve (clips
unmarked picosecond transients by up to 3.88 % of full panel on the current
DAC's residual charge, 164.5 % of `open_y` on `|error|`'s zero trough, 1.96 % on
buffer current, and 4.05 % on buck `lx`, and protecting clipped points with
float64 extras inflates `buck_stage` past its float32 baseline); exact float64
extras for every sample inside `open_x` (doubles `buck_stage`'s abscissa data vs
the split uint16 grid); resampling curves onto a uniform abscissa grid (clips
narrow peaks by 79 % on buffer gain and 99 % on the current DAC); delta-varint
encoding of quantized x (saves under 1.5 % of figure data on five of six
benchmark pages once curves share abscissae).

**A line's operating point is its own measure's call's, joined to the block's
schematic by the netlister's own names, and the page and the summary name the
call whose snapshot they show.** A line's "Schematic" tab, of a block with a
drawn schematic, shows the operating point that its call's simulation kept
(ledare/toolbox/ngspice/docs/decisions.md, "Every simulation keeps an operating
point ...") on the block's own scene view: each net's voltage, the measurement's
nets marked, each MOSFET's current and by how much it is in saturation, `vds`
less `vdsat` as the finger conducts (a finger that the listing gives turned
round, as an extraction names every other finger of shared diffusions, by
`-vds`), its tag short ("+187 mV", or "42 mV past") and in words on hover and in
the table's column ("in saturation by", "42 mV past saturation"), as a red
signed figure was misread; within 50 mV dashed, and past saturation in the
warning colour, as the destructive one is for the spec's failures alone; beside
a device table; of a noise line, each device's share of the analysis's total
over its whole band, and after layout the rest as "wiring and other"; and "How
it is measured" puts the fixture's voltages and its sources' currents on the
fixture. The view joins a snapshot to the schematic itself, as nothing upstream
does, by the join that a look's tables of the bias point read too (the crate
`sim_capture`, ledare/sim/capture.rs, `Join`, moved below the view by
proposals/done/looks.md, step 6), and names its nets and sources by the page's
keys of its own (op.rs): before layout by the schematic's cards (`xm6`), after
layout by the places and units of the pool's block under test
(`RunnerPoolInfo`'s `block_under_test`, which no check's action of the view's
reads anew); a device of several fingers sums their currents and
transconductances and takes the voltages of its finger of least margin, and a
card that no device is found of, a dummy's, is left out and counted. Each
distinct snapshot of a check is held once; by default the snapshots take their
bytes of the 2 MB trimming threshold (`curves::BUDGET`) before the curves, at
most a quarter of what remains after figures and favoured per-member samples
(past that share, only the favoured conditions' snapshots are kept, whatever
their size), while `--all-curves` lifts that threshold so every condition's
operating point is kept. The summary names, at each line's worst condition, the
three MOSFETs closest to leaving saturation, in words where past it ("M5 15.83
mV past saturation, M2 +542.4 mV"), or the three largest noise shares. The
block's scene view under "Schematic" keeps no panel, as its device table is the
tab's. Each fixture's drawing shows its own measure's call's readings, and where
its measurement has its own condition says the whole condition that the call ran
at, as the call's own request of the runner's first round records it
(`CallSnapshot.ran`), since a measurement that sets its temperature alone runs
at its test's corner and supply; the Schematic tab and the summary prefer a
solved snapshot to a failed one, name the condition that its call ran at, and
say how many of the line's calls ran there where there are several ("of the call
of offset, one of 2 calls"), and where a line's measures kept different
operating points the tab offers each (tab_schematic.mjs, `opChoice`). A card is
named as the netlister names it (ledare/toolbox/ngspice/compile/spice_writer.rs,
`spice_name`: `XM1` of SKY130's subcircuit MOSFETs, `DD1` of GF180MCU's
primitive diodes; fill.rs, `card`), which a test holds to the cards that the
netlister writes of one device of each kind on each PDK (card_names_test.py),
and the nets inside the block are its circuit's own by name, dots and all.
_Rejected:_ the operating point in the layout of the `Curve` tab (it is no
curve, and a noise line's share would hide its spectrum); the join in Python
before the view (a second reader of the capture's outputs); every Monte Carlo
sample's snapshot (none is a line's call that the page shows). _Rejected:_ the
first measure's snapshot (a pinned measure's drawing showed another call's
readings, and a failed solve hid a later valid one); the measurement's own
condition in its words alone ("125 °C" left the corner and supply that the call
ran at unsaid); the condition rebuilt in the view from the test's and the
measurement's (a second account of what the plan did, beside its record); a card
guessed as `x<part>` and `<part>` (a native diode, `dD1`, went unjoined); the
nets inside the block of no dot (a net `M1.d` was dropped).

**A verification view's drawings descend into the block under test and its
children, as the schematic view's do: a fixture's block under test opens the
block's own drawing, and the block's drawing, in "How it is measured" and under
"Schematic", its drawn children's; the page holds each distinct drawn module
once, and keeps where each drawing was left per line; each level shows what the
page can truthfully say of it.** The owner's request of 2026-11-27: a bench
often has little in it, and its block under test is what a reader opens next.
The levels are the schematic view's of a scene alone (schematics.md, "A view of
a scene alone opens the levels that its host holds once, ..."): the page's
`.schematic-views` holds the block's drawing and each distinct drawn module
below it once (`BenchView.block_levels`), each fixture's view opens the first
from its block under test, and the block's view under "Schematic" is that level
itself, so that a page grows by the hierarchy once, however many fixtures and
tabs show it. The view's rules give `bench_view` the block's declarations, its
`.schi` file and its children's, through the schematic view's provider
(`_BlockViewChildrenInfo`, `_schematic_view_hierarchy`), the view's own inputs,
which no check reads. Where a drawing was left, the instances entered from its
root, is kept by its line and its drawing (embedded.mjs, `paths`), so that a
copy placed anew at another condition, or after another tab, shows the same
level; going up within a copy restores its parent's zoom and scroll. The
breadcrumb stands in the drawing's own frame, and the page gains no bar or
panel. Each drawing's box is its column's whole width, and of one height at
every level: of the tallest proportion among its own drawing and the block's
levels, within the least and most heights that it had (140 to 240 px of a
fixture's, 140 to 250 px of the block's), so that the box stays as it is while
the reader descends (schematics.md, "A view of a scene alone opens the levels
that its host holds once, ..."); a change of level takes the page's hover text
anew, as the block that was opened no longer stands under the pointer. At the
block's level inside a fixture the drawing shows the measurement's own call's
operating point inside its block under test, as the Schematic tab shows a
line's: its nets' voltages and its devices' currents and margins; at the
fixture's level, its roles, values and readings, as before. Inside an instance
it shows that instance's own: the join (op.rs) keeps each device inside a child
block's instance by its path, `X1/MN` (after layout, those that the places name
by their paths, `X1.M3`), and each net inside one, `xdut.x1/mid`, through each
module's cards of the block's circuit, beside the block's own devices and the
instance's share of the noise, which stay as they were, so that the summary and
the device table are the block's. The capture keeps the schematic's nets inside
an instance before layout and after it alike, after it by the nodes that the
extraction names them by, the same path (`v(xdut.xx1.mid)`,
ledare/spec/measurements/framework/captured_test.py, "an extracted module keeps
its schematic's nets"), and none of the pieces of wire between them (`y.t0`); a
net of which it holds no reading shows nothing, and its hover text says that the
capture holds none. A port, the block's own as an instance's, is no node of its
own in a capture below the level that names its net: before layout it is one
node with the net that it is on, the fixture's or the parent's, whose voltage is
the port's, plainly; after layout the extraction's wiring parts the block's or
the instance's own node at the port from that net, so at every level below the
one whose capture names the net, the block's level inside a fixture and under
"Schematic" included, its tag names the net whose reading it is ("out: 3.279
mV"), and its hover text says so and whose it is ("y: the net out of transfer,
which this port is on: ..."), as the owner's review found the outer net's
reading taken for the voltage at the transistor, first inside an instance and
then at the block's own port. Every hover text that states a snapshot's value, a
net's, a port's, a device's, a source's, an instance's ports' or a share of the
noise, at every level and in both tabs, the device table's margin's too, says
whose it is: the condition that its call ran at (its measurement's own where it
sets one, `CallSnapshot.ran`), its check and its call, from the snapshot that
the value came from, by one helper that all of them call (`whoseOf`), so that no
new one states a value without it; and a net's range over the line's conditions
counts the distinct conditions that its values are of, so that a call pinned to
its own condition gives one value, not a range over the line's. Two instances of
one block show each its own values; inside an instance, its devices' shares of
the noise by their paths, and the rest of the total, "wiring and other", the
block's alone. A device chosen in the device table is the block's: where the
block's drawing shows an instance's level, it goes back to the block's first,
and while it shows one the table marks the instance entered; what a fixture's
view selects at the block's level is the block's, so that a port's net lights
the roles that bind the fixture's net that it is on, as another view's does, and
below it no role. *Rejected:* a bar for the breadcrumb (the page's views have
none, and the bench view's test holds that it has no bar); the block's drawing
held once a view (each fixture's view and the block's would grow the page by the
hierarchy); a level's place lost to a condition's change (the view is placed
anew at each, and the reader would climb down again); the device table of the
level shown (the table is the block's line's, and its order and its words are
the block's devices').

**The page's interaction is an Alpine component of the selection's state alone,
its data plain objects outside it, a line's detail opening in a row under its
own, one at a time, and the page a shadow host.** The verification view's
fragment, as every view's, assumes that its host provides Alpine and never holds
it; a page is the views' shared frame, `view_common::html::page_with_alpine`
(ledare/view/common), which provides it once after the fragments, so that the
layout's view under "Layout" has its sidebar and inspector. The view's
interaction is an Alpine component (component.mjs, `component`), its markup
written by Rust with Alpine's directives (live.rs) in a template that the script
mounts once Alpine is there. Alpine binds the table's rows and heading rows, a
heading's "+", the tabs, the stage's and the order's switches, the conditions'
grid, list and switches, the device table, the disclosures, the detail's texts,
the selection and its keys, and the hover text; what is computation stays the
script's functions, which fill the elements that call them (`x-effect`): the
plots' descriptions (drawn by the views' shared renderer, see "Plots of every
view are drawn by the shared renderer from a plain-data description"), the
strips' descriptions (drawn by the views' shared widget, see "In-cell strips of
every view are drawn by the shared widget from a plain-data description"), the
numbers' formatting, the snapshot's join, the annotations handed to the
fixtures' and the block's views, and the whole-pixel padding. Only the selection
is reactive (the stage, the order, the open line, its condition, tab, vector and
device, the focused line, and what is open); the page's data and the models made
of it stay plain objects outside Alpine's proxies, and a strip reads the
selection unwatched, so opening a line redraws no strip. A line's detail opens
in a row of the table under the line's own row, as the owner found a detail
below the table too far from the row clicked, and one at a time, by the owner's
decision: opening a line closes the open one, a click on the open row or Escape
closes it, and at the opening none is open; `--focus` and the hash open exactly
the line that they name, at its condition and tab where they say, and scroll
nothing, and the hash names the line last opened or changed, `results` closing
the open one. The detail is one element, which the script moves into the open
line's detail row; the closing row keeps a static copy of what it showed (inert,
its Alpine directives removed) while it closes, so that the closing and the
opening animate together and the page's height changes in one step. Each line
keeps its detail's state while closed (its condition, tab, vector or figure,
overlay, device and disclosures), and shows it again when opened; the stage and
the order are the page's. A detail row, and a test's facts under its "+",
animate their height, 180 ms ease-out, none where the reader prefers reduced
motion: their wrapper clips (`overflow: clip`) and never scrolls, its content
laid out at its final width from the start; the animations of a change start
together after Alpine has drawn it, every height read and then written, and
follow content that grows while opening; at rest the wrapper has no height of
its own, its views are measured again, and the page ends on a whole pixel,
however the transition ended (a timer ends it where no `transitionend` comes).
When a detail has opened, its row and the top of the detail are brought into the
host's view (`scrollIntoView`, nearest) where the row isn't wholly in it, as a
detail closing above the clicked row moves the row up by the old detail's
height; the host's view is asked of an observer without a root, as a frame of
its natural height shows all of itself, and nothing scrolls while the animations
run. A row's chevron at its left turns where its detail is open; the arrows move
a focus marker over the lines' rows, which Enter or Space opens or closes; the
marker that meant the chosen line marks the focused one while its row holds the
browser's focus, which a click on the row gives it as the arrows do, so that a
click elsewhere takes it away; and an open row has its own look, its chevron and
the rule that runs down its detail. A strip's dot opens its row at that
condition. A row's chevron stands a clear gap after the rule, and a heading's
"+" on the chevrons' column, so that the tests' names, the lines' names and the
"Line" heading begin at one edge: a "+" at the table's edge, further from its
name, stood against the frame's border once the table had a frame. The detail is
compact by design, as one under its row must be, measured at 728 px: its claim
on one line, the rest of what it says (what measures it, where its limit comes
from, its test, what its value is of) behind one "more", closed; no title, as
its row names it; the chosen condition's sentence, which repeated the row and
the grid, a readout at the tab row's end (the condition, its value and margin,
the other check's value), the sentence on its hover; an axis's switch in the
conditions' caption row, the unit at its other end, and what the ◂ marks mean on
their hover; a figure's legend on one row, its type's sentence behind "how this
is read". Its two columns stand side by side down to a page of 600 px (a
container query), the left one the tab's (the conditions beside the curves, the
device table beside the drawing, a measurement's description and roles beside
its fixture, the rest of its account behind a disclosure), as a right column of
400 px or more wrapped them below 711 px once the detail was inset in its row;
the drawings are capped in height and zoom. Where the claim or the readout
doesn't fit its line, it takes a shorter form, never an ellipsis inside a
number: the claim its limit's expression left out, then its value's expression
shortened in its middle, its comparison and its value always at its end, and
whole on hover and under "more"; the readout without its relative figure, then
without the other check's value. The page's top row is the layout's and the
schematic's views' toolbar, its rules taken from their own stylesheet
(`view_common`'s chrome, by `html::chrome_bar`) so that the three can't drift
apart: the switches at the left, the chosen one in their blue and bold, and at
the right the block's pill, "miller_ota · sky130A"; a short notice of the
failures beside it where any line fails or errs ("✕ 2 of 17 lines fail after
layout"), as a failing line far down the table must not be missed, and none
where all pass, as the table says so; the tightest line is what "Tightest first"
shows (the summary still names it); the files and the nominal supply are the
first line of what the results rest on; the page's title and the fragment's name
say the block, the PDK and what the page is. A detail's tab row takes the same
chosen look; its smaller switches (an axis's, a figure's or its vectors, noise
or voltages) a quieter one, their chosen one bold on a tint of the blue. The
component owns no embedded view: the fixtures', the block's and the layout's
views are placed in its slots as their own scripts make them, and keep their
state; two fragments on one page are two components that share nothing, and the
component names nothing globally (`x-data="$el.ledareSpecView()"`, a property of
its own element). Without Alpine the fragment shows what the server wrote, its
lines, their limits and, of a check, their worst values and margins under their
tests, and says that the view is interactive where its host provides Alpine; the
embedded views keep their own behaviour without it. A test's heading is a
heading: a band across the table on the panel surface, its name bold in the
text's colour; the column headings are smaller, semibold and muted, on the same
surface with the frame's rule under them, as the sign-off view's table has them,
so that the two views' tables read alike (the owner's choice, on a mock beside
the sign-off view). Every row is ruled off from the one above by the text's
colour at a tenth, the first row under a band too, so that a band never runs
into its first row, and a band by the frame's rule; an open line's detail is
ruled off from its row by a line that starts right of the blue rule at its left,
so that the blue rule runs unbroken from the row into its detail. It is one
button the row's width, its "+" and its name, the name its label and
`aria-expanded` its state, so that a click on the name opens the test's facts as
one on the "+" does; the "+" is shown always in one look, at rest, on hover and
open (its glyph a "−" then), its cross or bar drawn on whole pixels rather than
a font's glyph, whose metrics vary. A chevron and a disclosure's triangle, which
have slanted edges, are smooth shapes: drawn as steps on whole pixels they read
as pixelated on a dense screen. _Rejected:_ the interaction as plain script that
builds its own markup (the owner's choice of Alpine for the views' interaction);
the whole data reactive (a change of line would redraw every strip, and 45
conditions' curves would be proxied); several details open at once (the owner
chose one); pinning the clicked row under the pointer by scrolling while the
animations run (a page in a frame can't keep the host's scroll in step). A view
of its natural height ends on a whole pixel, its bottom padded up to the next
one after every change of its content (`wholePixels`), computed only by a
ResizeObserver on its root, which the browser calls after every layout that
changes the root's size and before it paints, so that the padding follows the
last change whatever made it and whenever it ends; a timer of the script's own,
run after a change, could run before a later layout (an animation's end, a view
placed), and is kept only where there is no ResizeObserver. A natural-height
results pane leaves vertical scrolling to its host. Its table frame can scroll
sideways when the table still exceeds it with the shortest names. A fitted frame
clips its contents, so that a host that fits its frame in whole pixels is left
with no scroll range of a fraction of a pixel, which would spend a trackpad's
first gesture in each direction; and a click updates the results in place, never
replacing the element that it was on, to which a browser may latch the next
wheel gesture. The role table follows a `ledare:select` of its probe group alone
(the host's `data-probe-group`, its fixtures' and its block's views'), and a
window listener leaves as soon as its view's host, or a shadow host that
encloses it, leaves the page, which observers of each root along that chain see,
the host's own root node's to the document's, not at a later event, as a
document's observer alone sees nothing inside an outer shadow root (context.mjs,
`listen`); each row's chevron is its disclosure, a button that the arrows move
the browser's own focus between, its `aria-expanded` its detail's state, so that
assistive technology follows.

**The bench and verification views are shadow hosts, as the layout's and the
schematic's views are (`view_common::html`): the host,
`div.ledare-view.bench-view` of `--id`, holds an open declarative shadow root of
the views' shared chrome, the view's stylesheet (bench_view.css) and its markup
in `.shell`, and in its light DOM its data, the fixtures' and the layout's views
and its script, bound to its host.** Its style scoped by its root's id kept the
view's rules from reaching out, but nothing from reaching in: a host page's
`table td` or `code` restyled its table and its code. The shadow root does both,
so that one stylesheet, with no id in it, serves every view, and a page's views
take one mechanism. Its script finds its host as theirs do (`findMountHost`, the
host's binding where a host runs it inside a shadow root of its own) and works
in the shadow root: its queries, its hover text, its keys, `scrollIntoView` and
the copies of the fixtures' views, placed in its slots as before, each a shadow
host of its own, whose `ledare:select` it reads by their ids in its shadow root;
the hash stays the document's, and the whole-pixel padding is the host's. The
host carries the height, where `--height` gives one, and a natural height is
`:host([data-natural="1"])`; the shared chrome's `:host` tokens are the shadow
root's. Without the script or Alpine, the server's lines show in the shadow root
as written, as the declarative shadow root needs no script. _Rejected:_ the id
scoping (a host's rules reach in); a shadow root that the script alone attaches
(a page without the script would show nothing); the fixtures' views and the
layout's in the shadow root as written (their scripts find their hosts from
where they stand, which inside a shadow root no script can).

**The verification view looks as the layout's and the schematic's views do, by
their rules: its frame, panels, secondary tabs, chips, legend row and tokens are
the views' shared chrome's (view_common's chrome.css), its plots the figure
renderer's (figure.css), its strips the strip widget's (strip.css), and a look
that only another view had moves into the chrome, never copied.** Its table
stands in the views' frame (`.frame`) flush with both inside edges. Its legend
row (`div.legend`) stands above it to explain the strips before they are read. A
measurement's account and what the results rest on are panels on the views'
surface (`.card`, `.inspector`, the token `--lv-card`), the last one headed by
its title and its count as the views' panels are (`.head > .title`, `.count`),
closed by default; a detail's tabs are the layout view's secondary tabs in a
strip (`.tabs.pills`), and its small switches the quieter bordered group of the
same family; identifiers that stand as tokens (a test's conditions and measures,
a role and its nets, the device table's names, the lists of what the results
rest on) are the views' bordered monospace chips (`.chip`, the look of the
inspector's jumps). An open detail has no box of its own: it stands in the
table's frame, where a panel's rounded border read as a box in a box. The blue
rule at its left ties it to its row and meets the frame's border. The frame
clips the rule at its rounded corners; it scrolls only a table that is wider
than the pane with its names at their shortest, and a fitted table never, so
that what the fit leaves of a pixel is no scroll range. The test's plus box and
the line's chevron share a centre, with both names starting after the same 24 px
gutter in spec order. The layout view's secondary tabs and legend row, the
schematic view's heading count, and the inspector's surface and chip became
shared classes, and those views stay the same to the pixel. The table's rows
keep their own type, 12.5 px, to give their names room at 728 px. _Rejected:_
the values copied into the view's stylesheet (they drift apart); a table inset
from the frame (a 2 px inset left a gap by the blue rule, and at 6 px the
Schematic tab's caption wrapped once more and its detail passed 420 px); a
legend rule of any `.legend` (it reached a schematic's own legend, an SVG
group).

**Plots of every view are drawn by the shared renderer from a plain-data
description.** A view says what a figure shows, and the renderer, a package of
its own (ledare/view/common/figure: js/figure.mjs, with plot.mjs and
labels.mjs), decides how it looks. The description is what JSON can hold: panels
stacked in one plot frame (the figure's `left`, a hint, as the view knows its
longest labels), with one x axis stated once where they share it, else each its
own, as two axes of one stack in s and ms would label the upper panel's curves
wrongly; each axis's label, unit, scale and domain (given, or taken from what is
drawn, or from the chosen curves alone, of a log axis their positive values);
curves, points and bars with a role that picks their look (chosen, faint, other,
plain), a gap being null, as anything but a finite number is, so that a trip
through JSON changes nothing; markers, lines with their role and forbidden side,
row labels, a legend and a caption. Distinct named chosen series on a panel take
colours from a small ordered, colour-blind-safe light/dark palette (`--lv-hue`
through `--lv-hue-6`, respecting `--chart-1`..`--chart-6`), assigned by greedy
graph colouring across the figure's panels so the same curve name keeps one
colour in every panel and names appearing alone on any panel are coloured first
to keep slot 0 (today's blue; when two such names also share a panel, the first
in figure order keeps blue); a curve's before-layout counterpart (`other`,
dashed or hollow) pairs by name, or unnamed with its panel's one chosen series
of its kind (one with no after-layout counterpart of its name takes its own
non-colliding slot where one is free; where a panel has more curves than
colours, a repeat is chosen to weigh least, counting more the smaller the
smallest panel that the two curves share) and solid marker dots take their
curve's colour while faint other-condition curves and plain siblings stay
neutral; panels with two or more named chosen series show an inline key in their
title row whose entries and curves emphasise on hover by stroke weight and label
colour without dimming. The crosshair reads out every chosen series on a panel
(continuous curves and discrete points alike, with point marks winning exact
ties) from drawn geometry inside the frame alone by nearest point within 20 CSS
px on screen, placing the dot on that curve with its colour, thickening the
hovered curve or point series on single-curve and multi-curve panels alike,
naming the curve with a colour swatch in the tooltip whenever the panel has two
or more displayed named series, and keeping only the vertical cursor line when
away from every curve. The renderer owns the layout, the ticks and how they are
written in the axis's unit (format.mjs, the twin of `view_common::display`, held
to it by a shared table, display_table.rs and format_test.mjs), where labels go,
the legend row, the crosshair and its readout, and drawing again at another
range (`redraw`): curves, bars and bands cut to the plot area, markers, points,
lines and labels outside it left out, ticks taken anew. When an x axis opts in,
`thinTicks` skips colliding given tick labels (reappearing on zoom) and
`readoutTicks` supplies a matching given tick's label to the crosshair readout
(descriptions without these options draw every label and format crosshair x
values in the axis's unit unchanged); discrete point series accept parallel
`data` maps making each point and agreeing columns (including wholly non-finite
columns on the x axis) clickable; and ring markers accept `role: "chosen"` for
an accent selection ring distinct from the neutral focus ring. A figure's state,
its description, its visible range and whether its caption is open, is its
host's (`ledareFigure`), changed through the renderer (`update`, `redraw`) and
never by swapping the host's children, as a view that morphed them in place kept
an earlier condition's description to be drawn again. Its rules (figure.css,
with the figures' inks) are under the host's class, `.lv-figure`, so they reach
nothing else, and a view that draws figures adds them to its shadow root after
the shared chrome (`view_figure::FIGURE_CSS`), as the verification view does;
they ride in no chrome, so a view without figures carries none of them. The
renderer builds on the views' shared modules (ledare/view/common: the element
builder and the writing of numbers), which know nothing of it. What is a view's
own stays in the code that fills in the description: of the verification view, a
line's limit and its sibling's, the chosen condition highlighted, the others
faint, the other stage dashed, which conditions keep curves, and whether "how
this is read" first opens. The verification view's plots became descriptions
without a pixel of change, measured on four blocks' pages at 728 px, dark and
light. _Rejected:_ a plotting library (a dependency in every page for what a few
hundred lines draw, in a look that isn't the chrome's, and zoom on its terms);
each view its own plot code (the next view would copy the verification view's,
and zoom would be written once per copy); a description that holds callbacks (a
Rust writer could not emit it, and the renderer could not draw it again at
another range without calling back into the view); a shared x axis as a flag
over each panel's own (their units and frames could differ); a left margin from
the tick labels (the verification view's tabs align figures whose labels differ,
and the page would change); one stroke colour for all curves on a panel
(multi-curve panels such as differential outputs and gate drives could not be
told apart); whole-viewport hover pinned to the first curve (left every other
curve on a multi-curve panel inaccessible and showed a reading in empty space);
placing the dot at the pointer's x and judging proximity by vertical distance
alone (leaves steep edges unreachable unless the pointer sits directly on the
edge).

**Every figure zooms and pans in the figure renderer, as the schematic and
layout views do: Ctrl or ⌘ and the wheel, or a trackpad's pinch, about the
pointer; a dragged zoom; a double-click all the way out; and panning by native
scrolling.** The owner asked for one zoom across the views, so it is the
renderer's (ledare/view/common/figure, `figure.mjs` and `range.mjs`) and a view
that draws a figure writes none. A wheel or a trackpad's pinch inside a plot
area, the frame of its axes (its margins, the tick labels, are the page's),
zooms both axes about the point under the pointer, by the views' calibration
(`wheelZoomFactor`), every step standing however small, so that a slow pinch
zooms as far as a fast one; a drag zooms to what it spans, mostly horizontal
zooming x alone, mostly vertical zooming y alone, and diagonal zooming both, a
press that moves under 3 px staying a click, so that a point is still chosen by
its click, and the click that ends a drag reaching no one: a drag is one-axis
when its perpendicular extent in CSS pixels stays within
`min(0.35·major, max(12 px, 0.08·major))` (held with hysteresis up to
`min(0.55·major, max(18 px, 0.12·major))` so wandering near the threshold does
not flicker), shown while dragging as two full-height or full-width dashed lines
enclosing the same faint tint as the two-axis rectangle (with non-scaling
strokes when the SVG scales down), and on a shared x axis also mirrored as two
full-height vertical dashed lines with the same faint band across every sibling
panel at the same data x during x-only and two-axis drags (while the dragged
panel keeps its rectangle alone in a two-axis drag and siblings show nothing in
a y-only drag), and on release committing the mode and extent of the last
preview drawn (in a two-axis drag, each axis whose clamped CSS-pixel span is at
least 3 px zooms, so a thin slip of a rectangle zooms the axis with enough
span), leaving any untouched axis's range and mode verbatim; a drag is one
pointer's with its button held, and ends without zooming on Escape (which then
reaches nothing else), a cancelled pointer, a blur, a move without the button or
with another, a redraw of the figure's panels, or its figure leaving the page,
and the clicks of its buttons' releases reach no one wherever they land, caught
at the window until the next press; a double-click returns to the domains. A
zoomed panel's wrapper is a scroller over a surface of the zoomed size, its plot
`position: sticky` and drawn again from the scroll position, which is the
visible range: a trackpad's pan keeps its inertia, stops at the data's edges and
goes on to the page from there, as in the schematic and layout views, whose
scrolling the owner asked to reuse rather than redo. Wherever a panel is laid
out, by a gesture, a resize, an update or a redraw, an axis whose scroll range
would be under two pixels at its size isn't scrolled, and a panel with neither
is no scroller, as a range of a pixel or so swallowed the owner's first swipes
before; its zoom stands all the same. Drawn again under a resting pointer, a
figure dispatches a `mousemove` there, so that any host's own hover handler
takes its readout anew or drops it, rather than the figure reaching into the
host: in the frame after the drawing, once however many drawings it had, never
of a drawing that its own handling caused, and only while the pointer is over
the figure, which is in the document and shown, so that a handler that draws the
figure again can't loop. Panels on a shared x axis zoom and pan across together,
each its own up. The zoom is a window of fractions of each axis's domain, so a
log axis and one turned round zoom alike; the reader's own zoom stops at 64
times (the 16 bits of a quantized curve still give steps under a pixel there),
and an opening range stops at 1024 times (safely inside browser scroll-surface
limits even at 4000 px width, widening any narrower opening to the narrowest
range the mechanism holds, centred on it), both never so narrow that an axis
with given ticks shows fewer than two of them wherever its window stands, zoomed
or panned. Opening ranges and reader zoom share this mechanism: an opening range
is active whenever anything determining the panel's unpadded whole range on that
axis (drawn data, own or sibling limits, reference lines, markers, or an
explicit domain) lies beyond it; whenever a panel is narrower than its whole
range (opened there or zoomed by hand), its title row carries a focusable toggle
chip ("Zoomed in · show all", offering "Whole range · zoom to reading" on the
whole range where an opening range exists) and every frame edge that drawn data
or the line's own limit continues past (by one data-unit predicate, with no
pixel threshold) is drawn torn in the accent colour with an edge note placed by
`labels.mjs` (on a shared x axis, left and right tears on every panel and the
note once on the last; a note that does not fit inside the frame without
covering an earlier label drops the limit's name and then drops the note while
the tear stays and the chip's accessible name and `title` always carry the full
notes, followed by any sibling limits, reference lines and bounds beyond each
edge, three an edge and then a count; a sibling's limit or reference line beyond
an edge tears nothing and gets no note, leaving the chip alone to offer "show
all"); a panel with no active opening range at its whole domain shows neither
chip nor tears. An update of the same axes (another condition) keeps each axis's
intent: following the new condition's opening range while still opened, staying
on the whole range after "show all", or keeping a manual zoom cut to the new
domains and their limits (and a `redraw` at the current range preserves each
axis's intent). A touch zooms nothing: it does on a figure what it does anywhere
on the page, scrolling it or pinching it, as the verification view's own rule
is, since a figure that took two fingers swallowed a two-finger scroll of the
page. _Rejected:_ a touchscreen's pinch (the owner never asked for it, and it
took the page's scroll); always zooming both axes on a drag (a time or frequency
axis and a voltage or gain axis rarely want the same zoom); a modifier key for
one-axis drag (not discoverable, and an extra chord to learn); a pure angle
threshold alone (fickle on short drags and too wide on long drags over low
stacked panels); a pure pixel band alone (too tight on long trackpad swipes
across wide panels, and misclassifies short diagonal drags); vertical guide
stems above and below the dragged panel's rectangle on a shared x axis (panel
titles already break the vertical lines between panels, and protruding stems
blur the distinction between a two-axis box and an x-only band); panning by
dragging (the drag is zoom's, and a scroller pans with the platform's own
inertia and hand-off to the page); the plot scaled as a picture (its lines,
labels and ticks would grow with it, and nothing past the domains' samples could
be drawn again); a modifier to pan (a gesture to learn, where scrolling already
pans everything else on the page); a slight zoom snapped back to the domains (a
slow pinch's small steps were each dropped).

**Parameters & Requirements, Verification and Signoff line tables use a reading
width of at most 50 rem.** The report controls align with the content. On a wide
screen the cap keeps field names near their values and limits near their results
and graphical strips. Narrow hosts still determine the available width. The
Signoff layout tab can use the full available width for its canvas. *Rejected:*
limiting only the strips, which would leave the numerical columns spread across
the browser.

**In-cell strips of every view are drawn by the shared widget from a plain-data
description.** A view says what a table row's horizontal strip shows, and the
widget, a package of its own (`ledare/view/common/strip`: `js/strip.mjs`,
`strip.css`, crate `view_strip`), beside `figure`, decides how it looks. The
description is what JSON can hold: `mode` (`"scale"` or `"even"`, where `null`
entries preserve their slot positions), an optional explicit `domain`
(`[lo, hi]` of finite numbers with `lo <= hi`; anything else is treated as
absent), optional lower and upper `limits` whose forbidden sides are hatched,
optional extra `marks` on the scale without a forbidden side (such as an
accepted bound), the main series' `dots` in their visual stacking order (each
with an opaque string or finite-number `id`, `value` or plain-data `beyond` edge
side for values JSON cannot carry such as `±Infinity`, `failing`, `worst`,
`typical`, and hover text `tip`), an optional `comparison` series drawn thin
above (a range with an optional typical tick, or a single open dot), an optional
dashed `estimate` stretch, and an overall `tip`; non-finite numeric values
(without a `beyond` side) and non-string/non-finite-number ids are ignored so a
trip through JSON changes nothing. The widget owns the scale rule (`resolve`):
when a valid explicit `domain` is given, the scale spans it directly with fixed
edge room (the same on each side, independent of dots and limits) so rows in one
column given the same domain align at the same x, limits and marks still draw
with no dots, ranges and estimates clip to it, and dots past either edge (or
naming `beyond`) draw past a `//` axis break as outward-pointing vector
arrowheads in a clear edge bay (with a count when more than one stacks there);
without a valid `domain`, the scale spans every finite value of the in-scale
dots, comparison, estimate, limits and marks (widening a limit's band to the
true place of any failing value, mark or estimate so nothing draws outside the
strip), keeps `0` in view for a single positive slot with no lower limit, widens
a one-value domain by a tenth each way, draws nothing when neither finite data
nor `beyond` dots are present, and gives each edge the room that what it carries
needs: most for `beyond` dots, less for an in-domain limit, least otherwise.
Every rule in `strip.css` is scoped under the host class `.lv-strip` and added
to a view's shadow root after the shared chrome (`view_strip::STRIP_CSS`) only
by views that show strips; the widget exposes its own ink custom properties
(`--lv-strip-fg`, `--lv-strip-ink-2`, `--lv-strip-hue`, `--lv-strip-bad`,
`--lv-strip-mark`), each falling back to the views' shared `--lv-*` tokens and
the host page's theme variables so a view can restyle strips without knowing
their insides. The widget's state (`{description, pick, ids}`) lives as plain
data on its host (`host.ledareStrip`) with no global registration and no
module-private per-host table, so separate bundled copies on one page
interoperate freely and drawn dot ids stay pinned to what was rendered even if a
caller mutates its description in place; a view updates a strip in place through
`update`, sets its chosen id through `setPick` (which holds the id as the view's
state and marks whichever drawn dot matches now or after a later `update`,
without redrawing), listens once on its table for the bubbling, composed
`CustomEvent` (`ledare:strip-pick`, `detail: { id }`) emitted when a pickable
dot is clicked, checks `isPickClick(event)` to skip its own row click without
inspecting strip DOM while letting the raw click keep propagating to page-level
handlers, and lets its chrome display the widget's `data-tip` hover texts
unchanged. The widget builds on `ledare/view/common`, which knows nothing of it,
nor does `figure`. What stays in the verification view
(`ledare/view/spec/js/strip.mjs`) is filling a description from a spec row
(value, margin or holds mode, stage comparison, Monte Carlo estimate stretch,
hover words) and driving `setPick` from the selection; its strip rules live in
`strip.css` rather than `bench_view.css`. A view may ask for the strip by
keyboard (`keyboard: true` in the description, off unless asked, so that a strip
that is only drawn, as a legend's example, has the DOM that it had): the strip
is then one control, not one for each of its dots, of which a row may have
hundreds; a tab stop of its own, or, where the view says so (`tabStop: false`),
one that the view alone gives the focus. Inside it Left, Right, Home and End
move over its dots and tipped marks in the order of their places on the scale,
which is also the order that it tells assistive technology (`aria-posinset`),
the current one named through `aria-activedescendant` while the focus stays on
the strip, so that redrawing its dots never drops the focus; it is entered at
its picked dot where it has one; Enter or Space picks a pickable dot with the
event and detail of a click, and does nothing on a mark; Up and Down are left to
the view; Left at the first stop and Escape tell the view that the reader leaves
it (`ledare:strip-exit`); and the current stop's tip is sent to the view as an
event (`ledare:strip-tip`), as the tip's layer is the view's and the widget
knows no view, a strip that is scrolled out of view coming back into view first.
A pointer is as it was: a press of any button on a dot neither enters the
strip's keys nor leaves a keyboard's focus ring anywhere. Both views' tables are
one tab stop, a row's disclosure (the sign-off view's as it was; the
verification view's from the page's load now, where no row was a stop until one
had the focus, and with Home and End between its rows, as the sign-off view
has): Right on it enters the row's strip, Left at the strip's first stop and
Escape come back to it, Up and Down go to the rows beside it from inside the
strip too, and Tab leaves the table from a strip as from its row; the disclosure
of a row with such a strip says so to assistive technology (the user's decision
of 2026-11-28, that a mark's and a dot's tip be readable without a pointer).
_Rejected:_ a tab stop for each dot (hundreds a row); a tab stop for each row's
strip (forty stops across a table, for rows that the reader never moved to:
built first, and found heavy in review); the focus moved onto the dots (a redraw
would drop it, and Escape would have to move it back); the widget showing its
own tip (a second tip layer beside each view's); a strip implementation per view
(the sign-off view would copy the verification view's scale, hatching and dot
styles and the two would drift); the strip as a kind of figure in
`ledare/view/common/figure` (an in-cell strip is a 22 px HTML bar positioned by
CSS `calc()` across a fluid table cell with no SVG axes, ticks, legend or
crosshair, whereas figures are multi-panel SVGs, so merging them would couple
unrelated renderers and stylesheets); a custom element with a shadow root per
strip (the global `customElements` registry is shared across the document and
collides when several bundled view fragments coexist on one page, tooltips via
`data-tip` and pick marking would have to cross a nested shadow boundary, and
because every view is already a shadow host, a nested shadow root per table cell
would only shield a strip from its own view's stylesheet, whereas `.lv-strip`
scoping already keeps the strip's rules out of the view and each view's
stylesheet is authored in this repository to stay clear of `.lv-strip`);
stopping raw click propagation inside the widget (hides dot clicks from
outside-click handlers on the host page); views querying `.dot` elements or
view-specific `data-*` attributes inside a strip (couples callers to internal
DOM and breaks opaque ids for other views).

**A spliced variant's verification view shows its `child_forms` via a top-row
`"Children"` toggle with a compact per-form tally, an in-place recursive box,
schematic instance badges, `"What the results rest on"`, and a matching tree at
the start of the plain-text summary, leaving targets without forms unchanged.**
When `SpecReport.child_forms` is non-empty (`ledare/view/spec/child_forms.rs`,
`js/children.mjs`), the stage word stays `"before layout"` (the parent's own
layout isn't read); the top row adds a one-button `.seg.children-seg` toggle
patterned after the sign-off view's Legend button, showing `"Children"` and a
tally by distinct form (`"2 extracted"`, `"1 schematic, 2 extracted"`,
`"1 extracted, 1 unplaced"`) so the top row stays compact regardless of child
count. Closed at first, clicking opens an in-place sliding `.children-box`
directly under `.rtop` (and a closed static `<details class="children-panel">`
in `fallback`) listing each child by parameter field: its form, target, LVS pass
with cell and 12-character GDS SHA-256 prefix (full digest in hover text),
recursive nested children for schematic children carrying forms (ready for Step
6), unplaced status on the active PDK, and underneath the undrawn-wiring note
(`"the wiring between <base>'s children isn't drawn"`). Spliced `report.resting`
lines flow into `Results.notes` and `"What the results rest on"` and are counted
with the rest. On drawn `.schi` blocks with `pex_overrides`, `fill.rs` records
per-level `block_child_fields` (`instance -> field`) from `block_levels`, and
`tab_schematic.mjs` / `embedded.mjs` annotate each placed child instance at root
and nested levels (including fixture `DUT` drill-down without a solved operating
point) using the contrast-tested `value` / `value strong` tag classes
(`"schematic"` / any extracted form, full or reduced). Clicking any disclosure
out of sight (line detail, Children box, test facts, `"more"`, or `<details>`
such as `"What the results rest on"`) scrolls it into view via `revealElement`
(`detail.mjs`, `IntersectionObserver` with bounding-rect fallback).
`summary::render` prints the same recursive tree right after the header before
`Results before layout`. When `child_forms` is empty, `Results.child_forms`,
`child_forms_unwired`, `block_child_fields`, JSON `cf` / `bcf`, fallback markup,
and summary text are omitted so plain targets emit identical data, fallback, and
summary output. *Rejected:* listing children as chips in the top row (doesn't
scale to converters with many children); putting `child_field` into
`schematic_view`'s shared JSON for all blocks (would perturb plain blocks' views
and leak spec-level state into `schematic_view`); adding a separate stage name
besides `"before layout"` (would obscure that the parent's own layout is
unread); a dedicated CSS tag color outside `schematic_view`'s contrast-verified
`.note.value` states.

**What the verification view defers: a bench shown on its own, all of a block's
fixtures without going through a line, which the owner deferred.** A bench shown
on its own, all of a block's fixtures without going through a line, is not
there: the owner deferred it.

**The runner's pool is the Python pool's rounds, on the planning tool's round
copy, a compile action and solver actions a stage: each round, the runner writes
each type's calls, the first round's plans and later a search's advances, each
type answers with its plans in its action (`LedareMeasurementCalls`), and the
runner gathers every type's plans into the round's plan and the stage's file of
simulations (`rounds.rs`, `gathered`), through the planning tool, which copies a
complete round; then the stage's compile action and its solver actions,
`_compiled_stage` and the solver target of simulation.bzl; and after the last
round, each call's extraction, kept by its id (`extracted.binpb`, a
`Responses`).** So a request of the runner's was the Python check's to the byte,
and a session's group, which the merge made of a stage's requests and the
compile program makes since step 6, too, but the loop's; the sign-off checks'
pools are the same rounds, compile and solver actions. A plan's identity is the
hash of the first round's calls and compilation inputs (`Requests` and
`CompileInputs` for each type, so fixtures, conditions and the block's choices
of estimates remain covered even though types see only `Requests`), as a
sign-off check's plan's is its catalog's, and a round whose type has no calls
answers the type's action (`answer --requests=...`) without starting its
program, as the planning tool copies a complete round. The runner holds a search
to its type's `max_stages`, from its description, where its advance plans a
stage past them, apart from the pool's stages and the program's own guard. When
it was made, a solver action's key held its pool's paths, so another pool's
actions couldn't share it: the runner's pool is the Python pool's rule,
`spec_simulations`, under its name, `<check>_simulations`, and with its
directories, so that its solver actions' keys were the Python's for the same
requests, and the switch reran only the sessions whose requests changed, the
loop's 15 of each OTA check. Since step 2 of proposals/done/bazel_sweeps.md,
every pool's sessions are the solver target's, under paths that name no pool and
no stage, so that a session's key is its request's bytes, the models', the solve
program's closure and the action's environment, which every pool, stage, block
and branch that asks for it shares (netlists_and_simulation.md, "A solver
session is keyed by its request, ..."); the pool keeps its name and its
directories but its results', which are the solver target's. *Rejected:* the
runner's pool simulating every session under its own name (each of the OTA's
twelve checks' sessions again, for no figure); the types called inside the
runner's action (their calls cached apart from each other's and the runner's, as
for planning); compiling or copying a round in the runner (the compile program's
bytes are in every solver action's key, and the simulator's deck would be the
framework's).

**An error that a measurement type's plan or advance answers with, and
`gathered`'s own refusal of one, is one message naming the test, the measure,
the condition by its values, the stage and the call's id, with the exception's
last line as its headline and any traceback indented below
(`rounds::format_call_error`), in the pool's runner (`gathered`) and the
in-process one (`data_run.py`, through `ledare.spec._runner`).** A type's
program sees only the call's id, so an error used to name the condition by its
index alone and no stage, and finding the failing corner took a probe. The
runner holds each call's `compile::Condition` and knows its stage, so it words
them: the corner, a passive corner other than the typical one, the temperature,
the supply as a scale, the swept axes, a Monte Carlo sample numbered as the
reports and `conditions.py` number it, the mismatch mask and a gradient. The id
stays in the message as the key of the call in the plan's and the calls' files.
The planner's own refusals of a call (`plan.rs`), a planned simulation that
doesn't compile in the pool, and a result that can't be read back still name the
call by its id alone. *Rejected:* the conditions sent to the types, so that
`program.py` words them (a type would see what it mustn't depend on, and every
call's cache key would change); the PDK in `CompileInputs`, so that the supply
is in volts (the coupling that `pdk_packages.md` step 6 removed, and a new
`First::identity()`); wording them in Python too (the traceback's parsing and
the condition's words twice); an error channel of its own beside the existing
ones (one message serves the command's output and `data_run`'s `ValueError`).

**A spec check's extractions, a search's advances and a spec view's show calls
name each analysis's plot in the pool's results, and each series its vector
there, holding no value; the actions that answer them take the results'
directories that the action that wrote them read, in its order (with the stamps
of their stale results' removal on the pool's own actions, which the view's
actions depend on through the pool's last plan); as every result that Ledare
decodes names its plot, the in-process callers' and the test facade's too.**
`spec_runner extract`, `advance` and the spec view's `figure_requests` read a
session's results as they did, holding what it read back of each finger's stress
to the estimate and opening each analysis's plot, its Arrow file mapped and
checked whole but its values, a plot that its session records as cut short
refused as of the simulation, which a look's tables alone read, as stored
(proposals/done/looks.md, step 12), so that they refuse, before any type runs,
what they refused, in the same words: a result missing or of another request, a
plot that isn't there, of no bytes, of another analysis or that the reader
refuses, and a vector that the fixture needs that the plot lacks
(`stage_results`); but each series is the position of the vector whose values
they gave, the last of its label, of the sweep the last of the first vector's
label (`stages::decode_analysis`), and each analysis names its plot: its
member's set of models, its session's directory's name, of a member of a session
of several its session's, its file's name there, as the stage's index names it,
and its points (`stages::decoded`). There is one form, every caller's:
`extract`, `advance` and `figure_requests` name plots, and so does the
framework's decode extension, for the in-process callers, which read the vectors
that a result names of memory, and for the test facade, which keeps the files
for its process's life ("A request of a type's calls has one form of a result,
..."). A type's program finds a session in the first of its set's directories
that holds it, which holds the result that the runner read, so `answered_calls`
(ledare/spec/simulation.bzl, shared by the pool's `LedareMeasurementCalls` and
the view's `LedareMeasurementShow` in `ledare/ledare.bzl`'s `_view_figures`)
gives it the same arguments, `--results=<set>=<directory>` in the reader's order
(`reading_arguments`' and `pool_files`' `results`), and the same directories as
declared inputs: on the pool's actions with their stale results' stamps
(`round.stale`), which order them after their removal as the advance is, and the
extraction is through the last round's plan; on the view's
`LedareMeasurementShow` actions, stale-results removal already precedes both
`LedareFigureRequests` (through `simulations.manifest`, the final round's merged
plan, and `runner.extracted`) and `LedareMeasurementShow` (through its requests
file, an output of `LedareFigureRequests`), matching `stale_results.bzl`'s rule
that readers outside the pool order through the last round's plan; the first
round's plans read no results and take none, so that their keys are as they
were. The directories are the action's inputs, which no build changes while it
runs, the promise on which the program maps its plots (program.py, `serve`), and
the answering tool, which is in every answering action's key, forwards them
unchanged (`//ledare/spec/runner:answer_forwarding_test` holds it of the built
tool). A look's tables are one more reader of a pool's results
(proposals/done/looks.md, step 4): the look's program finds each analysis's plot
as these do, through the stage's index (`spec_runner::stages`), takes the
results' directories of the pool's stages and its last round's plan as its
inputs, which order it after their stale results' removal, and maps each plot of
a session's directory in place, writing the columns that a query reads into a
table of its own where these name the plot to a type. Every file that the
runner's command line and `figure_requests` write of a message whose size the
data decides, a type's calls (plan, advance, extract and show) and its compile
inputs, a round's plan, its stage's simulations, the refused calls and the
extractions, is encoded through buffa's `try_encode_to_vec`, so that one that
would pass 2 GiB fails its action, naming it, a type's calls by the type, and
its whole encoded size, where `encode_to_vec` panicked (`spec_runner::encode`,
`calls_bytes`, `encoded`): buffa's own count, which is exact to 4 GiB and stops
there, so that a larger message is said to be at least that, but a type's calls,
whose requests and views' entries are counted apart past it, held to what buffa
encodes (`//ledare/spec/runner:runner_test`). What the runner encodes again of
what it read keeps `encode_to_vec`: the first round's calls and compile inputs
of a pool's identity, which are the files that `plan` wrote through the checked
encoder, so that they encode again to the same bytes (a file of another writer's
could encode larger than it was read, as a map's entry written without its key
does, which no action of a pool gives the runner). A request of a type's calls
is one protobuf, which can't pass 2 GiB: a downstream block's long transients
passed it, and the runner panicked after every simulation had run; and the
values were a second copy of the plots in the disk cache, about 8.6 GiB of
extraction requests, 1.6 GiB of advances' and 0.4 GiB of show requests on one
machine. The cost is the answers' caching: an extraction's or a show's answering
action is keyed on every stage's results' directories of the pool, and an
advance's on those of the stages before its round, so that a change to any of
those sessions reruns every type's answers, where a type's answers were keyed on
its own results alone; an answer whose own sessions didn't change gives the same
bytes, so that on its account the rerun stops there, one action deep, and an
answer whose bytes changed reruns what reads it, its stage's compile action, its
pool's collection and reports, or its view, as any change to its results did
(note that `LedareBenchView` also takes the pool's ordinary results directories
directly for saved curves and operating points, `simulations.results`, so a
changed saved vector reruns the view even when every extraction and show
response is unchanged); and each answering action stages the directories in its
sandbox, an empty file of calls too, which starts no program, and on remote
workers each takes them as inputs, as the action that wrote its calls does. At
the change for extractions and advances, on one machine, one CPU an action: the
reports of the OTA's, the StrongARM's, the double tail's and the current DAC's
checks on sky130A, before and after layout, each pool's `extracted.binpb` and
every round's plans, plan requests, merged plans and request directories were
the same bytes, of 23,062 files of the pools' those of 38 extraction and advance
calls alone not, and no solver, merge or deck compiler action ran; the eight
pools' extraction requests went from 1,472,218,956 bytes to 3,847,020 and their
advances' from 330,254,202 to 185,626, the double tail's `comparator_offset`
extraction from 535,705,775 to 80,697; and, the median of three Bazel runs that
the actions were made to execute, `LedareRunnerExtract` of the double tail on
sky130A before layout went from 3.40 s and 1,058 MiB at its peak to 0.06 s and
9.0 MiB, and of the StrongARM from 0.55 s and 185 MiB to 0.04 s and 6.8 MiB;
`LedareRunnerAdvance` of the StrongARM's three rounds from 0.29 s to 0.48 s and
51 MiB to 160 MiB to 0.01 s and 6.5 MiB; `LedareMeasurementCalls` answering the
double tail's `comparator_offset` extractions from 1.57 s and 1,075 MiB to 0.63
s and 46 MiB, the StrongARM's `decision_threshold` extractions from 0.21 s and
89 MiB to 0.14 s and 43 MiB, and its three rounds' advances from 0.28 s to 0.60
s and 89 MiB to 198 MiB to 0.19 s to 0.28 s and 44 MiB to 46 MiB; and an
answering action's sandbox's set-up, about 3 ms before, to 36 ms of the double
tail's `comparator_offset` extractions, whose eight results' directories hold
740 files of 573 MB, 17 ms of the StrongARM's `decision_threshold` extractions
and about 20 ms of an empty file of calls. At the change for show calls, on the
same machine, one CPU an action: on the OTA's, StrongARM's and double tail's
`sky130A` verification views (covering both schematic and post-layout checks, 26
show response files and 9 view outputs `.html`, `.binpb`, `_summary.txt`), every
show response file and every view output was byte-identical and no upstream
action or `LedareBenchView` ran; the 26 show request files went from 159,002,352
bytes to 2,410,782 bytes (66.0x smaller), with the double tail's
`comparator_cycles` from 31,126,240 to 151,240 bytes each, its
`comparator_offset` from 9,030,269 to 2,872 bytes each, the StrongARM's
`decision_threshold` from 23,474,576 / 23,474,548 to 24,836 / 24,808 bytes, and
the OTA's `amplifier_swing` from 5,286,995 to 966,335 bytes each; and, the
median of three Bazel runs forced to execute `LedareFigureRequests` and
`LedareMeasurementShow`, `LedareFigureRequests` went from 0.103 s and 104.5 MiB
peak to 0.020 s and 7.4 MiB on the double tail schematic (0.106 s / 110.5 MiB to
0.036 s / 13.7 MiB post-layout), from 0.082 s and 81.8 MiB to 0.017 s and 5.2
MiB on the StrongARM schematic (0.088 s / 85.5 MiB to 0.022 s / 9.5 MiB
post-layout), and from 0.028 s and 20.7 MiB to 0.013 s and 7.2 MiB on the OTA
schematic (0.030 s / 24.5 MiB to 0.017 s / 11.0 MiB post-layout);
`LedareMeasurementShow` for the StrongARM's `decision_threshold` went from 0.192
s and 89.4 MiB to 0.164 s and 44.6 MiB schematic (0.181 s / 89.0 MiB to 0.167 s
/ 44.3 MiB post-layout), for the double tail's `comparator_offset` from 0.152 s
and 60.0 MiB to 0.138 s and 46.1 MiB schematic (0.146 s / 60.2 MiB to 0.142 s /
45.7 MiB post-layout), and for the double tail's `comparator_cycles` from 0.683
s and 216.6 MiB to 0.704 s and 177.7 MiB schematic (0.660 s / 213.8 MiB to 0.730
s / 174.1 MiB post-layout). *Rejected:* a copy, for each type, of the vectors
that its calls read, as an Arrow file beside its requests (each type's answers
would stay keyed on its own sessions' values, but the waveforms would be written
a second time, and the disk cache's size is the larger cost); the requests file
streamed, a call written and read at a time (no message would pass 2 GiB, but
the copy would stay, in the disk cache and in each action's time); each type
given its own sessions' directories alone (a stage's results are one tree
artifact, of which Bazel gives an action the whole); the program finding a plot
by a path in its request (the request's bytes would depend on where the action
ran: "A measurement type is a program of its own, ...").

**Compilation is one action a stage, the PDK's compile program's
(`LedareCompile`), of the file of simulations that the runner gathers of every
type's plans; until step 6 of proposals/done/pdk_packages.md it was the deck
compiler's action a type and round (`LedareMeasurementCompile`), whose responses
the runner gathered into requests that the merge then merged.** The compile
action is keyed by the stage's whole file, so a change of one type's plans
compiles the stage's every simulation again; its solver actions don't feel it,
as each is keyed by its request's bytes, which change only where a simulation's
do. The per-type action, Rust since step 4 of proposals/done/measurement_api.md
(Decided 3, steps 4h and 4j), had cut its execution from seconds to milliseconds
on the OTA's and the StrongARM's pools, and from 46.54 s to 21.02 s on
`current_dac_sky130A_postlayout`, whose `code_transfer` compiled 3,088
simulations in 19.05 s standalone, most of it serializing a 1.12 GiB response,
which a stage's compile action doesn't write, as its requests are each
session's, merged as they are compiled. *Rejected:* the per-type action kept
beside the stage's compile (the requests that it wrote were the merge's input,
which the compile program replaced with its own, and the framework linked the
simulator's deck compiler to run it); compiling in `spec_runner gather` (the
simulator's deck in the framework's program, which the dependency test refuses).

**Every session's result reaches a search's advance or an extraction after what
it read back of each finger's stress is held to the estimate, by the
coefficients that `ledare/spec/dut` writes, as `preparation.check_read_back`
holds a call's alone, by the same check (`readback.rs`, which the sign-off
checks' reading calls too and preparation.py through `ledare.spec._readback`, in
the words of the Python check that it replaced), and after each analysis's plot,
its Arrow file of the session's result, is decoded (`spec_decode`: `results.rs`
and `lookup.rs`, through `waveforms_read`) by the fixture's nets, ground,
voltage sources and the stage's planned probes (`--plans`, from each simulated
round's uncompiled `<type>_plans.binpb`, keeping the lookup out of every plan
and first-round call); a session that fails either fails an advance's round, as
a sign-off check's pool's planning fails, and refuses its call's extraction,
which keeps the error by its id, which the report records as the test's; a
simulation that its session records as failed fails no round: its call ends
failed, in ngspice's words; and a result that the filesystem fails to give, as
too many open files or an I/O error, or anything but a file in its place, fails
the action wherever it is read, as block.py's `raise_transient` fails dut's, so
that Bazel caches no refusal of the machine's.** A result missing, of another
request, that doesn't decode, or that lacks an expected vector, plot prefix or
resolvable probe is the data's, a refusal (`Unread::Data` of results.rs), in
words that name no path of a plot, so that a report that records it is the same
wherever it is made; a plot's file that won't open or map is the machine's. A
type's program reads no PDK's coefficients, and of a session's plots only the
vectors that its results name ("A measurement type is a program of its own,
..."), the runner having opened each plot and found each vector before any type
runs ("A spec check's extractions, a search's advances and a spec view's show
calls name each analysis's plot ..."), so both checks and decoding are the
runner's; the verification views' curves (`ledare/view/spec/curves.rs`) read
each analysis's plot directly via `results::analysis_plots`. A simulation whose
session records an analysis of it as failed, aborted or following an abort in
the same reading of the circuit, is the simulation's (`Unread::Failed`;
proposals/done/looks.md, step 11), found before its read-back or any plot is
read (`stages::failure`), an abort's words before those of an analysis that
followed one where a call has several simulations (`stages::worse`): a search's
advance asks its type nothing and writes the call to the round's calls that
ended failed (`spec_runner advance --failed`), and the round's plan marks it
failed, its history and its state kept, and complete, as nothing advances it, so
that the pool's last round accepts it (`PreparedInvocation.failed`,
`rounds::gathered`), while the round's other calls go on; its extraction is its
error, its type not asked, which the report records as the test's at its
condition and as an error of each reduction over a group that holds it, never a
figure of the members that remain; the verification view gives the error in
place of its curves; and an in-process caller raises kernel.py's
`SimulationError` of it. In a Monte Carlo session of several seeds, the seed
whose analysis failed is failed and the later seeds are measured, as a seed
reads the circuit again. The plots' reader refuses a plot of a failed analysis,
cut short, unless its caller asks for one as stored (`Session::plot` and
`Session::plot_as_stored`), so that a reader that never asked what became of an
analysis can't measure one that failed. A session's result records the failure
(`SessionResult.failed`, step 12 of proposals/done/looks.md), which
`Session::read` reads, and each plot of a failed analysis is marked, which
`waveforms_read` refuses unless asked for one as stored, a second refusal beside
the record's; a test gives a reader a failure by the session's result alone, as
a solve program writes it (`stages_testing::Failing`, `Pool::record`), no reader
taking one otherwise. *Rejected:* the read-back held in a Python program of the
framework's beside the types' (a Python start each round, for arithmetic); held
after the extraction (a type would read results that its netlist's stress didn't
give); a failed simulation failing an advance's round, as a result that the data
doesn't give does (one failed call would stop every other call's search, and the
build's failure would be the action's, which no cache keeps); the failure's
words kept in the round's plan (each reader reads the session's record, which
holds them, as the extraction of a call that a search didn't advance must).

**The runner writes each shard's report of a spec check as the Python check
wrote it, in an action of its own after the extractions (`spec_runner report`),
the check's cases dealt round-robin among its shards by their sorted names, the
block's Places case among them (the Determinism case was dropped with the move
to `//ledare/spec/dut:block_under_test`, steps 2 and 3 of
`docs/proposals/done/block_under_test_in_rust.md`): the records that the
block-under-test action wrote; the supply's cap, its kind and sources, and the
tests that state a supply above it; the mismatches of Ledare's choosing, by its
plan's sessions; what its sessions simulated and read back of a finger's stress,
each distinct session once; each test's measurements at each condition, the
tests in their names' order, each named `test_<name>`, and so in the chosen
mismatches' tests, where the plan's ids name the spec's tests without the
prefix; and the summaries and text of the crate `reports`.** A test's
expectation that reads a reduction over its conditions is a case of each group
of them that it keeps, `<class>.test_<name>.<label>[<index>]`, dealt with the
conditions' cases by the sorted names, its measurements after those of its
test's conditions ("A reduction over a test's conditions is held at each group
of the axes that its expectation keeps, ..."). So a sharded check's report, its
shards' merged in their indices' order by the merge that the reading has
(`reading.merge`), was the Python check's, the errors', the summaries' and which
of the worst cases that tie is kept among them, which no global order of the
measurements would keep (`//ledare/spec/runner:runner_test`). Each expectation
is evaluated natively (`evaluation.rs`): its value, then its limit, each an
expression typed in the units of its names' values and evaluated by the quantity
crate, a measure's figures read from its call's extraction by its id, and a
statistic of a population from its samples' or cases' figures in their order:
`sigma` and `mean` as the crate's estimates, with the estimate's arithmetic ("An
expression of a Monte Carlo statistic is the estimate's arithmetic, ..."), and a
sensitivity to a gradient as the worst over the direction, a quantity; then
stated, made and recorded by the crate `expectations`. Every expression of an
expectation — its value and every bound of its limit, a band's tolerance among
them — converts in the test's scope (`spec_format::tree(..., true)`), as the
checker converts every expression in `Scope::Test`, so a limit reads a measure's
figure by its fields, keys and positions and `layout().coupling` alike, while
refusing a statistic of Monte Carlo samples by its type (`Checker::limit` before
simulation, and `Figure::quantity` or the relative tolerance's number check at
evaluation) rather than by turning off the converter's expectation paths, which
also refused subscripted figures in limits. A call of a test at a condition that
has no extraction fails the condition before any expectation, as the Python
catalog's read failed a case, recording one condition-wide error (empty `label`,
unset `expectation`); otherwise each condition-level expectation in
`test.expectations` is evaluated independently in written order: one that can't
be evaluated or recorded (as of a figure that its type left unset, an unspread
statistic, or a runtime unit mismatch) records its own `TestError` at its place
in the spec with its `label` as written and its position among the test's
expectations (`TestError.expectation`, matching grouped expectations' errors),
while the later expectations of the test still evaluate and record their
measurements or errors (within a single `each(...)`, keys recorded before one
whose record fails are kept and that `each(...)` records one error, while later
sibling expectations still evaluate). A condition that records neither
measurements nor errors records "made no expectations". Spec-report readers that
attribute errors to individual expectations — `words.rs`, `datasheet.py`,
`sweep/render.rs`, and the verification view (above, "A line of an expectation
held at groups of its test's conditions is its...") — display `test/label` for
labelled errors at a condition or group (narrowing missing-summary `**ERROR**` /
`error` cells to errors covering that label, and attaching per-expectation
errors only to the owning expectation's cells in the view); the sign-off table's
spec-held check (`spec_held.rs`) stays conservative over any error of the test.
An error's words are the runner's, not Python's: a refused call records its id
and its extraction's error, the type's own or the runner's refusal of its
results, where Python recorded the traceback of the reader that raised; an
expectation's error, its place in the spec and why, where Python recorded the
traceback of the method; and a block without a layout said "<module> has no
layout cells, ..." of a test that reads the layout, where Python's traceback
ended in a RuntimeError, where every check before layout, also of a target
without a layout, now leaves that test out ("A spec check before layout reads
none of the block's layout, ..."). So a report that recorded an error wasn't the
Python's to the byte; one that recorded none was, as the OTA's twelve reports
were at the switch (proposals/done/measurements.md, step 5), and
`//ledare/spec/runner:runner_test` holds the chosen mismatches of the same plan
to the records that the Python check's `record_chosen` made, written down when
it went (`//ledare/spec/dut:chosen_records` writes the plans). *Rejected:* the
report written in Python from the runner's figures (the expectation core's
crates are the runner's, so that both runners share one implementation); the
report written by the pool's last action, `collect` (the pool would read the
spec, so that an edit of a limit reruns its actions); each expectation reading
its calls as it needs them, a refused one failing it alone (a refused extraction
fails the whole condition once rather than repeating the same simulation failure
for every expectation); stopping a test at its first erroring expectation and
listing the skipped labels in the error message (still discards
already-simulated measurements and failures of later expectations and breaks
post-layout `known_violation` matching for skipped labels).

**The checks read a spec of data's DC states and activities through the runner's
crate `spec_fixtures`, which builds each hook's testbench from the bench's
fixture at the check's condition, as the runner builds a measure's, and places
it around the block under test: every sign-off check's pool's Rust programs, the
electromigration check's planners, the hot carrier check's of its channels and
the pool's readings' program, and the symmetry check's planner and readings'
program, link it, and read the hooks' file, a `DataSpec`, that their actions are
given (`--spec-file`; `DataSpecHooks` in ledare/signoff/measure/hooks.rs); and a
check's Python, the children test, reads them through a spec's class that Python
makes of it: ledare/spec/data_spec.py makes a `Spec` subclass of the spec's
files, generic in the block's messages, each DC state an `@operating_point`
method and each activity an `@activity` one, its reasons in its class statement,
and each hook's testbench built by the extension `ledare.spec._hooks`, placed
around the instance's own block under test, as `Netlist.build` places it; and a
check's program imports it as it imports a Python spec's class, by the reference
`ledare.spec.data_spec:<path>`, `<path>` its hooks' file, by its runfile or in
an action by its path in the execution root (`hooks_spec` of runner.bzl).** The
electromigration and symmetry checks' pools read them through the class until
their programs were Rust's (proposals/done/measurement_api.md, step 7): the Rust
programs, given the hooks' file as the Python was given its reference, wrote
every request and every check's readings of every block's pools to the Python's
bytes (the comparisons of steps 7c and 7d, and the gates of steps 7f and 7g),
and a Rust program builds its hooks with no Python interpreter in its action.
They link the runner's crate too, for its read-back of each finger's stress
(`spec_runner::readback`, through the stages' crate `signoff_prepared`), so an
edit of the runner reruns their planning and readings actions, which write the
same requests and readings where it changes neither, so that no solver action or
report reruns. Every check that reads a spec's hooks, the symmetry,
electromigration, voltage and hot-carrier checks, the others that read the
electromigration check's pool and the children test, read a spec of data's
unchanged when blocks' specs became data, as a sweep can, which reads them in
process: what it reads of a Python spec's class, it reads of this one, and each
testbench was the Python hook's, every check's first stage request by request
and its report the Python's to the byte, of the OTA's twelve checks' blocks and
PDKs (proposals/done/measurements.md, step 5, (d)). At the switch, a block's
spec reference and its runfiles changed, and no check's program; and the
extension links the runner's crate `spec_fixtures` alone, its fixtures' builder,
so that an edit of the runner's planning, pool or report reruns no check, where
one of how a fixture is built does, as it may change what the checks simulate. A
Python plan's identity named its spec's class (preparation.py's
`_configuration`, which step 8 of proposals/done/measurement_api.md deleted), a
spec of data's this module and its spec file's name, so a pool's plan, merge and
reading actions reran once at the switch, and no solver action, whose requests
were the same bytes; a Rust planner's plan's identity is the hash of what its
pool is planned of, the hooks' file's bytes among it (`PoolIdentity`,
ledare/signoff/measure/identity.proto), so the electromigration check's pools'
plans, merges and readings reran once at step 7f, and the symmetry check's at
step 7g, and no solver action. *Rejected:* a program of the runner's that writes
the hooks' testbenches as an action's output (the conditions are each check's,
which it computes from its use's lifetime, the nominal condition or its
parent's, so each check would plan in two actions or the runner would compute
every check's conditions; and the in-process sweep, which checked its variants
in process, had no action to read); the checks calling the extension themselves
(each check's code would change, where a class leaves them as they are); the
checks ported to Rust at step 5 (they were Python, and porting them was step 7's
work); the Rust programs reading the hooks through the class (each action would
start Python to call the crate that the program links); the extension on the
whole runner's crate (every edit of the runner would rerun every check); the
class named as the Python spec's, to keep a plan's identity (it would claim a
module that no longer exists).

**A spec of data's tests run as a spec check's targets alone, a sweep's
variant's too (`ledare_sweep`); in process, a test or a script makes and answers
their calls one by one (`data_run.calls`, below), and a test that checks a spec
on a block under test that no block's target writes declares a spec check of its
own, whose program writes that block under test (proposals/done/bazel_sweeps.md,
step 3).** The in-process sweep ran a check's rounds in process through the
runner's crate, `data_run.run`, each round merged and simulated by the loop of a
pool's stages in process (`stages.py`, deleted at step 4) through the run's
session cache, so that a variant's report was what the spec check of its
parameters writes; it went with that sweep, whose variants are now the block's
own targets'. Its other callers, which ran a spec on a circuit of their own, are
spec checks of their own: `rules_for_tests.spec_check_report` takes a test's own
program of the block under test, `dut_module` with its library in `dut_deps`,
which takes the arguments of `//ledare/spec/dut:block_under_test`, invokes it as
a subprocess via `//ledare/spec/dut:program`, and writes the block under test of
a circuit that the test derives, as the OTA's plain pair, its fingers dealt to
the members by their side of the axis (blocks/ota/plain_pair_dut.py), and the
Miller OTA's sensitivity circuit, its extraction without the MIM's overlap
(blocks/miller_ota/sky130_overlap_sensitivity.py). Its pool plans and simulates
as a check's does, and its rounds are targets that a test reads, as the overlap
check's plan test reads its first round's merged plan without a simulation. A
test whose figure is a block's check's reads that check's report, as the double
tail's coupling test reads its check after layout. *Rejected:* `run` kept for
those callers (a second description of a pool's sequence beside the pool rules,
and the loop of a pool's stages in process kept for them alone); a test's
circuit as a block or a variant of its own (no parameter places a finger on the
other side of an axis, and a perturbed extraction is no layout's); a dut
program's option of the test's (every check's program would carry a test's
circuit).

**A block's test or script that measures beyond its spec runs its bench's
instances as its spec's tests call them, `data_run.calls`, at the conditions
that it picks and with the parameters that it changes, each call answered alone
by its type, `data_run.answered_alone`: no testbench of its own.** A waveform
that a check simulated is read in Bazel by a look (proposals/done/looks.md, step
4), whose tables are a build's outputs: `data_run` stays for a script that
measures, which varies a call and reads its result, where a look reads what a
pool simulated, solving nothing of its own. `calls` gives each type's
`PlannedCalls(requests, compile_inputs)` of a test's first round, as the runner
makes them, on the block under test that `ledare/spec/dut/program.py`'s
`block_under_test` builds (by invoking `//ledare/spec/dut:block_under_test` as a
subprocess from runfiles), its schematic, its extracted netlist or a copy of
either that a diagnostic changes: each instance's parameters resolved at each
condition, and the fixtures that place the block. `answered_alone` plans each
with a fresh instance of the type's class, compiles its plans with the PDK's
compile program, each call's simulations alone (`compile_rust.py`'s
`compile_responses`), has each stage's simulations compiled and solved in
process by the PDK's two programs (`kernel.execute`), holds each session to what
its read-backs found of what its netlist states, of every seed that the session
simulated, as the pool holds it before a measurement reads it, reads each
simulation's plots, the sessions that the solve program wrote in a directory of
the call's own, through the stage's index (`_decode.simulation_results`, the
runner's Rust reader, by the labels of the simulation's bindings), each result
naming its plot, and holds the vectors that they name in memory, read of the
files before the directory is removed ("A request of a type's calls has one form
of a result, ..."), the one way that a call is simulated in process, which
Ledare's tests share (ledare/spec/measurements/framework/sessions.py), and
extracts its result with another, given the vectors of each call's last stage,
or gives the error that the type, compile program or reader gives; of a search,
each stage after its plan's is an advance of the one before, from its results
and its state, by another fresh instance, compiled by the PDK's compile program,
at the plan's condition, until an advance ends it, as the runner advances it,
and its result is extracted from its last stage's results and its end's state,
so that a script finds a search's result at one condition as a check finds it at
each. `call` picks a test's one call at the nominal corner and temperature, a
supply's scale, a sample and the block's own axes, `parameters_of` and
`with_parameters` read and change its parameters, and `measured` gives its
result or raises its error, which the current DAC's bench tests used first and
the mirror bank's and the StrongARM's since; the StrongARM picks its call
itself, at a condition's own temperature and gradient, which its bench's one
fixture allows (blocks/strongarm/bench_calls.py). So a block's bench tests and
its scripts measure the fixtures that its spec checks, at a finer step or with
another integration, as the current DAC's bench tests and its characterization
do (blocks/current_dac), rather than a description of the testbench in Python
that could drift from the bench's. *Rejected:* a testbench built in Python
beside the bench's (a Python bench's, which a port removes, and a second
description of each fixture); a bench and spec of the script's own (each
fixture's drawing copied); instances of the bench's own that only a script reads
(a bench holds what its spec checks); the type's program run through the harness
on the calls (`measurements/harness.py`, which runs a type on a fixture of its
own, a process for each file of calls, where the class answers in process); the
calls merged and simulated as a round (a script varies one call, which shares no
session with another, and a test reads one call's result without the spec's
expectations); a search's call refused, its advances left to the runner (`run`,
which ran every condition of a test, where a script measures one, and read its
figures through the spec's expectations, and went with the in-process sweep).

## A spec's class

**A test reads each measure's result by the name that declares it in its
`measures`.** A test names its bench's instances,
`measures = [offset := bench().offset]`, and its expressions read each by its
name (bench_format.md); `monte_carlo(...)` or `gradients(...)` around an
instance gives its population, one result a sample. The runner reads the results
before it evaluates the test, which never sees a bench. A test so states each
measurement once, and then expectations on results: a test that received its
bench called each measurement again with its declaration's arguments, which had
to match, six of them in the current DAC's transition. Two names whose
measurements make the same request share its simulation, as the pool runs each
request once. *Rejected:* results by position, in the declarations' order (two
results of one type swap silently, as the low-offset OTA's offset at its
condition and at the nominal one would, and a population of several calls needs
a rule of its own); passing the bench, as Python tests did before their port
(each measurement stated twice); a derived spec, whose class derives from
another's (a derived spec's overrides hid what its block's spec checks; a check
belongs in the block's spec, where every use gets it, and a looser limit in the
requirements, as data), which data_spec.py's classes, each made of one spec,
never are, as `Spec` refuses.

**A test of Monte Carlo samples or gradients reads a measurement that simulates
only what the test reads.** Each sample simulates its measurement's analyses
again, at each of 16 gradient cases or of 30 to 100 Monte Carlo samples, so an
analysis that the test doesn't read costs it at every sample: the OTA's
`test_offset` read the offset of a measurement that ran an AC analysis too,
whose chunk of 8 seeds after layout on sky130A took 2.50 s where the operating
point alone takes 2.21 s (the low-offset OTA's, 8.21 and 6.35 s). So the OTAs'
offsets (ota.bench's `offset`, an AmplifierOffset, as folded_cascode.bench's and
miller_ota.bench's are) are measurements of an operating point alone. A bench
may give each figure a measurement of its own, as the OTA's its offset, supply
current and DC gain, which costs no session: the requests of a testbench's
operating points and AC analyses at a corner and temperature, with the same
probes, in one stage, share one, a Monte Carlo chunk's seed by seed, as their
decks differ only in the lines of their own ("Requests that differ only in their
testbenches' own sources' DC values ..." in
ledare/toolbox/ngspice/docs/decisions.md); or, for its tests at other
conditions, it may keep together the figures of one simulation that they read,
as the StrongARM's `cycles`, each cycle's decision, its time, its reset level
and its energy of one transient. *Rejected:* a measurement of all that a
simulation gives for a test of samples (the OTA's former `follower`, above); a
measurement for each figure in every bench (the figures of one analysis are read
together, as the OTA's `loop`'s unity-gain frequency and phase margin, and a
bundle costs nothing where its requests share a session).

## Requirements

**What a use requires of a block is data, which its spec reads.** A block's
requirements are the conditions under which its spec measures (a load) and the
limits that the spec holds the measurements to (a delay, an energy factor, an
area), as its parameters are its sizes. A block declares a message for them
beside its parameters message (`InverterRequirements` in `inverter.proto`), and
`requirements/<pdk>.txtpb` holds the values, with comments that say where each
comes from, as the parameter files' comments do. Its fields are required, as a
limit of 0 would pass or fail without a word. What a use sets is a requirement:
its conditions, such as a load, and the bounds that the spec checks the block's
figures against. What defines how a test measures, and the physical checks of
the circuit, stay in the spec's code: the conditions over which it measures
(corners, temperatures, supplies), the output levels at 0.95 of the supply, the
switching threshold's window. `ledare_block` builds `:<name>_<pdk>_requirements`
for each process, from the file of `requirements_files` (keyed by process as
`parameters_files` is, naming the same processes), which may be one that
`ledare_values` writes from a dict over the block's own file, or from none for a
block without one, and checks it against the message that the spec declares: a
misspelled or ill-typed field, a missing one, a quantity without its value or
its unit (`min_phase_margin {}`, which would read as 0), or of another dimension
than its field's ("parameters.py calls the loader's checks ...", above), fails
the build, naming the block and the process, and so does a spec whose message
has required fields and no file. The spec tests before and after layout, the
symmetry test, their simulation pools and the sweep read the built file from the
block's LedareBlockInfo (netlists_and_simulation.md, "A spec check's simulations
and arguments are rules that read the block's LedareBlockInfo, ...", and
signoff.md, "The symmetry and matching tests' simulations and arguments are
rules ..."). The block names both types, in its verification's
`parameters_message` and `requirements_message`, and the spec's expressions read
the requirements as `r()`, which its checker types field by field; a bench reads
them where it builds a fixture, so that a measurement that takes a value of the
requirements states it there, as the inverter's load, `capacitor(r().load)`. A
limit that depends on what the spec varies stays derived: the file holds the
energy per load C V², and the spec multiplies it by the load and the supply's
square at each condition. A limit that is a constant per process is one value,
with its provenance in its comment: the inverter's area on sky130A is
`max_area { value: 30.5e-12 unit: "m^2" }`, "1.25 times the 24.4 µm² that its
cell took when the limit was set". A budget that one use gives several blocks is
a constant of a `.bzl` file, which each block's BUILD file loads and gives its
requirements through `ledare_values`, so that each number is written once and a
spec gets it only through its requirements: `SAR_ADC` in
`blocks/cdac/requirements/sar_adc.bzl`, what the SAR ADC states about the blocks
around its capacitor array. It holds the budgets that one block gives another:
the column width, the comparators' and the preamplifiers' `max_width` and the
array's `min_width`; the stage load, the array's `stage_load` and the stage's
amplifiers' `load`; and the supply current that the analog domain's blocks may
draw, the stage's amplifier's and the preamplifier's (`max_supply_current`),
whose sum is the power switch's `load_current`. And it holds what the converter
states about each role that two or more blocks fill, on every process, also
where one block alone fills it there: the comparator (the StrongARM, the double
tail), the preamplifier (one block per PDK) and the stage's amplifier (the
folded cascode, the Miller OTA), such as the comparator's clock and smallest
input, which the preamplifiers read too, and the stage's settling time and full
scale. So the blocks of a role read one number and can't drift apart. What a
block chooses itself, its costs and its regression guards, is in its own files.
Such a file holds data and simple composition, never sizing logic (blocks.md, "A
.bzl file of blocks' values holds data and simple composition, never sizing
logic"). The requirements are part of what a spec's prepared measurements are
for (the catalog's identity), as its parameters are. A sweep varies parameters
only, and checks every variant with the block's requirements on the sweep's
process.

Every block with a spec declares a message of its own, possibly empty (a block
may have none: "A block without a spec", above), and keeps its use's conditions
and limits there, not in constants of its spec: the seven around the SAR ADC's
capacitor array, which first moved only the budget that it gives them, were the
last to move the rest (proposals/done/block_instances.md, "A use's requirements
are data"). `NoRequirements` stays as the message of a spec that requires
nothing, as `NoParameters` stays for a generator without parameters: Ledare's
fixtures declare it, `Spec[NoParameters, NoRequirements]`, and need no
requirement files, but a block declares its own, where a use's requirements go
once it has some. A spec given no requirements gets its message with nothing
set, which fails, naming the fields, if the message has required ones. A number
that a test compares with stays the spec's where it isn't what a use sets, or
can't be read from the requirements: a condition that a test declares with
itself, when its class is defined, before there are requirements, such as the
current mirror's sweep of its input currents, which stays beside its corners and
temperatures; a check that the circuit is what its parameters set, beside the
budget on what it costs, such as the OTA's supply current within 20 % of its
bias's and the current DAC's codes within 10 % of nine reference currents; a
check of the circuit's physics, such as the RC filter's passband at 0 dB; the
share of a budget that each gradient may take, the same in every spec ("Every
spec assumes the gradients ...", below); a block's own split of a use's budget,
its designer's choice, which the spec also measures whole, such as the Miller
OTA's share of its settling time for slewing and the preamplifiers' bandwidth,
to settle in half the comparator's clock period; and a bound on a measurement's
quality, such as the StrongARM's on the half-width of the bracket in which it
finds its threshold. What a use holds the block to, or needs it to swing over,
is a requirement, though a bench factory reads it as a stimulus: the voltages at
which the mirror bank's loads and the current DAC's receiver hold their outputs,
the OTAs' output ranges, and the stage's virtual ground, at which its
amplifiers' inputs stand, low where their PMOS pairs work, a fraction of the
supply by PDK (`input_level_per_supply`). How a bench drives the block to
measure it stays the spec's or the bench's, though a use would drive it alike:
the low-offset OTA's reference at half the supply, the follower's input, and the
current DAC's 1 ns control edges through 100 Ω drivers. *Rejected:* requirements
as fields of the parameters message (a sweep varies parameters, and a variant
would carry its own limits; a use's requirements and a block's sizes are chosen
by different people, the parent's designer and the block's); the limits as
constants of the spec (another use of the block, such as the buffer's second
inverter, would need another spec, the subclass that
proposals/done/block_instances.md rejects); a limit that is constant per process
stored as its inputs, `area_taken` and `area_room: 1.25` (two fields for one
number, which the comment gives as well); a figure as a number in a unit that
its field's name or comment gives (nothing checks it; a quantity states its
unit, `m^2` or `um^2` alike, proposals/done/units.md); a default for the
requirements type, so that a spec not yet moved could write
`Spec[CurrentMirrorParameters]` (Python 3.12's `TypeVar` has no default: it
needs typing_extensions' or Python 3.13's, and it would have served only while
the blocks moved, as every block was to have requirements); the type as an
annotation of the attribute in the spec's body,
`requirements: InverterRequirements` (ty doesn't check it against the base's,
and the framework would find it otherwise than the parameters' type); for a
budget that several blocks share, a Python module that their specs import, as
`blocks/cdac/sar_adc.py` was (a limit that their requirements don't show, and
that a variant can't change), a target that fills it into their requirements
(more machinery for the same result), or a copy in each block's requirement
files, kept alike by a test (each number written seven times); a rule by
readers, a value in `SAR_ADC` where two or more blocks read it on a process (it
breaks where one block alone fills a role on a process, as the Miller OTA does
on sky130A, and a role's statements would move between files as its blocks gain
or lose processes); removing `NoRequirements` once no block declared it (each of
Ledare's fixtures would need a message of its own that says nothing); for the
current mirror's input currents, a sweep of indices into the requirements, as
the current DAC's sweeps its receiver's cases (the conditions that its reports
name, currents now, would become indices).

**A use states where its chip runs for its lifetime, which a check finds by its
type.** The junction temperature at which a use's chip runs for its lifetime,
and the supplies that it runs at, as fractions of the nominal supply as
`supplies()` takes them, are a `ledare.Lifetime` (ledare/parameters.proto), a
field of the block's requirements message, which every block names `lifetime`,
but which the electromigration test (signoff.md, "A layout's wires and cuts are
held to the PDK's electromigration limits ..."), the voltage test (signoff.md,
"A block's devices are held to the PDK's voltage figures at its use's supplies,
...") and the children test (below) find among the message's top-level fields by
its type (`message_type.full_name`; `requirements.lifetime`), as the layout
finds `ledare.SingleCuts` fields, never by a field's name; a field inside
another message isn't found. Two such fields, none on a target whose `unchecked`
doesn't name `electromigration`, one that the use's file doesn't set
(`HasField`, so that a stated 0 °C stays apart from none), and one without a
temperature or supplies fail the tests, naming the target, the PDK and the
field. The temperature is a quantity of `degC`, `{ value: 125 unit: "degC" }`,
which the checks read by `value_in` in °C. The test takes its limits at that
temperature and simulates its currents there, at each supply that the use states
and every MOSFET corner with every passive corner
(`corners() * passive_corners()`); the corners are all that it chooses, as a use
can't choose its die's. Two equal supplies, or one not above 0, fail the test
too. Each use states both, each value's source in its comment; a family of
blocks shares them through a `.bzl` constant, as `SAR_ADC` states its blocks'.
No product here states its lifetime or its supply, so today's uses on gf180mcuD
state 125 °C, the hottest temperature at which any block's spec checks that it
works, at which the folded cascode's parameter file reckons its widths, and
those on sky130A 90 °C, the temperature of SKY130's own limits (signoff.md,
"SKY130's limits are its standard cells' tech LEF's, ..."), a cooler life than
125 °C, but for the inverter's, which states 125 °C, against Ledare's rough
estimate of SKY130's limits there: the blocks are demos of the framework, so one
sky130A block exercises the estimate, and the buffer, which places the inverter,
passes at 90 °C (decided by the user: proposals/done/estimates.md, decision 9);
and supplies of 0.9, 1.0 and 1.1, `pvt`'s tolerance, on gf180mcuD, and of 0.9,
1.0 and 1.083 on sky130A, 1.95 / 1.8 at most, beyond which SKY130's models of
its 1.8 V devices aren't valid, which the voltage test holds them to (decided by
the user: proposals/done/signoff.md, decision 3), each with comments that say
so; a use hotter than every column of limits, the PDK's and Ledare's estimates',
fails ("no source covers ..."), and a higher supply on sky130A fails the voltage
test, unless the target lists it. The checks that read the pool hold the use at
its temperature, and no spec's test reads it, so that a use's temperature moves
the pool's results alone. The test, not the message, requires the field, of
every use that it measures on any PDK, naming the target, the PDK and the field,
so that one rule holds for every block; a target whose `unchecked` names
`electromigration`, whose opt-out `voltages` follows, states none. *Rejected:* a
fixed field name (a misspelt one would turn the check off without a word); an
attribute of `ledare_block` and `ledare_variant` (a use's requirements in two
places, away from the files that comment each value's source); a fixed 125 °C in
the check (every use held as if its chip ran there for life); `pvt`'s 0.9 to 1.1
applied by the check (a framework constant that no one names); the union of the
supplies at which the spec tests (chosen per test for what each measures, and no
operating range); the temperature in `@operating_point` or in the PDK's
descriptor (it is the use's); the message, or a block's field of it, named for
the electromigration check (the voltage check reads the same supplies, which
would come from a requirement named for another check:
proposals/done/signoff.md, decision 2); every sky130A use at 125 °C, where its
spec checks that it works (five targets in three packages fell short of the
estimated column, the buffer's, the double tail's and the resistor-load
preamplifier's, as step 5 of proposals/done/estimates.md measured), and none
(the estimate exercised by Ledare's fixtures alone).

**A child's use runs no cooler than its parent's, and on at least its parent's
supplies where it joins them, which the parent's children test checks (decided
by the user).** A die has one temperature, so a child can't run cooler than the
block that places it, and every use of a block is a target whose suite qualifies
it at that use's requirements (blocks.md, "Every use of a block depends on a
declared target, ..."): a child target that stated a cooler junction would be
qualified for a longer life than it gets. So the parent's
`<name>_<pdk>_children` test (`cooler` in ledare/children.py, beside
`misplaced`) fails, naming both targets and both temperatures, for a child whose
`ledare.Lifetime` states a cooler temperature than the parent's, and, where one
of the child's `SUPPLY` ports joins one of the parent's `SUPPLY` ports' nets, in
the parent's schematic or through modules of its own code (an array's unit
cell), for a child whose `supply_scales` don't reach from the parent's lowest to
its highest; a child on another domain, as on the power switch's switched
`vvdd`, and a ground, whose supply no use scales, needn't. The remedy is a
variant of the child for that use. The test checks and doesn't inherit: each use
still states its own. A use that has no electromigration check states no
lifetime and is exempt, and so is every child of a parent that has none: one
whose exceptions file's `unchecked` names `electromigration`, as decided, and,
decided on step 6 of proposals/done/electromigration.md (commit 81ad717a1), one
without a layout, whose wires nothing holds to the limits: its circuit-only
sign-off reads its use's lifetime where its spec declares a DC state or an
activity, but holds no wire at it (signoff.md, "A target without a layout has a
circuit-only sign-off, ..."). The children test reads each child's use from
BUILD (`--child-use=<field>|<spec>|<requirements>`, beside its `--child`, the
requirements empty when the parent has no layout or no spec, or for a child
without a layout), its spec and its requirements on the process, which the
children's structs of the parent's LedareBlockInfo carry; the parent's and
children's electromigration opt-out status arrives as opt-out-only
`CheckExceptions` binaries (`--listed=electromigration|<file>` and
`--listed-child=<target>|electromigration|<file>`, carrying no shortfall items
or reasons so edits to them don't rerun the children test), and `--no-layout`
marks a layoutless parent; only the children test gets a child's requirements,
so that a change to them rebuilds no parent's parameters. framework_tests's
`buffer_children_arguments_test` checks what BUILD writes of a parent whose
children state lifetimes, so that wiring that left out a use, or exempted a
parent with a check, can't leave `cooler` checking nothing unseen. The buffer
and its second stage state one chip's lifetime (`_SHARED` in its BUILD.bazel),
and its first stage, the inverter's use, the same on gf180mcuD and a hotter 125
°C on sky130A (proposals/done/estimates.md, decision 9), so they pass; the
buffer's electromigration test holds the inverter's cell, flat, at the buffer's
90 °C, and the inverter's own test at its 125 °C. *Rejected:* no check (a parent
at 125 °C could place a child target checked for 85 °C); the parent's
temperature inherited by its children (a child target's requirement would no
longer say what its own suite checks); the check in the parent's
electromigration test (the children test already reads every child target, and
which targets a parent may use is its question); supplies checked between every
child and parent (a child on another domain needn't share its parent's range); a
use without a layout required to state a lifetime wherever it is a child (only
its circuit-only sign-off reads one, of a spec that declares a DC state or an
activity, which then requires it).

## Qualification tables

**A block's qualification table is rendered from its reports, which are build
outputs, by a binary of every block and variant with a spec; no table is in the
source tree, nor the overview's measured areas.** READMEs keep design reasons
and historical experiments, and say how to render the current figures, which
they don't copy. A spec check is a build action that writes its report whether
or not the block meets its spec, and its test only reads it
(netlists_and_simulation.md, "A spec check is a build action per shard, ...").
`name_qualification_table` renders the datasheet of the block's reports on every
process, before layout and after it, and its launcher, which a sweep's variant
has none of, writes it for `//ledare/tables:render` (signoff.md, "Ledare renders
every block's and variant's sign-off table, ..."); both depend on the reports'
targets, and nothing renders a table from a report in `bazel-testlogs` or
`bazel-bin`. So no check runs twice: its test, the table and whatever else reads
a report, such as a tool that compares designs by their margins, read the one
that the check wrote (../decisions.md, "Specs record values, limits and margins
at declared conditions"). And a stale report can't be read: whatever needs a
report fails to build when its check or its simulations do, where
`bazel-testlogs` kept the last report that passed, of the layout before, and a
table was refreshed from one before its simulations' failure was seen (commit
64b0fff25). Rendering retains failures, confidence bounds and missing
verification: a table names a check's failures as its report does, a listed
post-layout shortfall too, as it fails (signoff.md, "A post-layout shortfall is
listed by expectation, ..."). The overview's measured areas, the cells' bounding
boxes in the committed layout goldens, render without drawing
(`//blocks:area_table`, which `//blocks:tables` renders with the blocks' other
tables); its budgets, power figures and their reasons remain authored, and a
test holds the overview's rows to the blocks whose areas render, in their order
(`//blocks:area_table_goldens_test`). That no table, nor the measured areas, is
in the source tree is signoff.md's "Ledare renders every block's and variant's
sign-off table, ...", with its reasons and what it rejects; so every block and
variant with a spec has a qualification table, as one that no one renders costs
nothing. *Rejected:* copying current measurements into several tables (they
drift); a block's opt-in to a table (`qualification_table`, which named its file
in the source tree); a writer that recomputes the reports (each check would run
twice, the spec test's and its own); refusing a report whose LVS report's
`gds_sha256` isn't the layout's that builds now (it catches only post-layout
reports, of a changed layout, and needs a reader of reports to know the layout);
reading reports from `bazel-testlogs`, as the datasheet did (it keeps what an
earlier build left, and Bazel can't give a test's outputs to another target).
[Usage](../../writing_a_block.md#qualification-tables).

**A change that moves some figures of a record or a README that a sweep or a
probe wrote reruns only the tests whose results it can move, and on today's
layout a tool's characterization that the text gives as the block's, and says
which figures are of which run; a figure of the past stays as measured, with a
clause where a reader could take it for the block's and its condition is one
that the spec no longer simulates.** The records (`qualification/README.md`) and
the READMEs quote runs by hand, each figure of a run on a date. A test that the
change can't move keeps its figures and their run's date, and a figure of the
block as it is comes from its reports, or, for a characterization of its sizes
that a tool beside the spec runs, from that tool rerun on today's layout. The
user decided so for the Miller OTA's passive corners on 2026-10-30; this entry
extends it to every such tool. Where a rerun moves a verdict more than the
change explains, the test runs again at the commit before the change, and the
text says what the change moved and what it didn't. A figure of a layout or a
size that the block no longer has, or of a scratch probe, is the reason for a
choice: it stays, with a clause where its condition is beyond what the spec now
simulates, such as a supply above the PDK's figure (above, "A supply that a test
states is capped ..."), and a reader could take it for the block's or compare it
with a current one (proposals/done/signoff.md, step 6b-2, with the sweep's
`--tests`). *Rejected:* rerunning every test of the sweep (it repeats what the
change can't move, such as the 100 samples at five conditions that are most of
the mirror bank's run, and folds in what other changes moved since the last run,
which the text would then give to this one); remeasuring past experiments (their
layouts and sizes are gone); dropping them (a README keeps historical
experiments, above); giving a characterization of a layout that the block no
longer has as the block's figures (it would describe a block that isn't; kept as
the reason for a choice, it stays, as above).

## Sweeps

**Sweeps run the block's own spec, through layout, as Bazel targets: a
`ledare_sweep` makes a variant of the block for each of its variants, checked by
the block's own targets (proposals/done/bazel_sweeps.md, the lead's decision 1
and its steps 0 to 3).** A sweep ([sweeps.md](../../sweeps.md)) checks variants
of a block's parameters with the spec's tests at all their conditions, before
and after layout, with DRC, LVS and the sign-off checks (next entry); a sweep
without layout, of a block with one or without, draws none ("A sweep of Bazel
targets without layout, ...", below). Each report is its variant's check's,
named, its block, PDK, module and netlist, before its records. A sweep is built
by its name: nothing of it that a wildcard of rules, `//...` or `:all`, reaches
draws or simulates, but its check, which builds the first planning round of each
variant's spec pool before layout (blocks.md, "A sweep's targets are `testonly`,
..."). Exploring the StrongARM by hand showed why each part matters: five
hand-picked conditions missed the real worst one, so a change predicted to reach
1.28 ns reached 1.34 ns (with the extraction of the time); and without LVS, an
extraction can look right and be wrong (signoff.md, "Post-layout results need a
layout that passes LVS"). Its variants' Monte Carlo samples deal Ledare's
estimates, as the block's checks' do, with the block's declines and overrides,
which they inherit (`inherit_estimates`), and the sweep's own over them, which
an exceptions file of its own states, each with a reason, to measure what an
estimate costs the block or how it fares at another figure, and its legend and
record say whose each is (decided by the user: proposals/done/estimates.md,
decision 2, and the proposal's step 1): nothing that it finds reaches the block
without the block's exceptions file's decline or override and its reason, which
review reads, and a variant copied from it meets the block's own in its tests. A
sweep's entries of the sign-off project each key's run's report from the
variant's sign-off reports target (`<variant>_<pdk>_signoff_reports`), with a
status entry (which is no report) for a key the PDK doesn't list or lists as
unimplemented, and a reader that depends on no `PdkInfo` ("A sweep's entries of
the sign-off are one for each key ...", below). Under `--keep_going`, each
failure's scope follows what failed: a failing run action, or a fault that the
sign-off rule finds in one check (`LedareSignoffFault`, in place of `fail()`),
fails that run's keys' entries alone (both keys of a run that answers two, such
as `drc` and `antenna`), leaving the variant's other reports intact; a failure
of a prerequisite, such as a simulation pool's planning or solving or an input
of a pool, fails every check that reads it; a failure in the variant's
exceptions extraction fails its sign-off whole (and where no report of the
variant built, its status and parameters entries being no reports, the reader
records one failure of the whole variant); and an analysis failure of
`ledare_pdk` or one of a PDK's tool targets fails every report on the PDK, while
the reader still builds and renders the table with each failed sign-off key
named by itself (`entry of <key>`).
`framework_tests/private/sweeps/attribution/check.sh` holds all five cases on a
real `--keep_going` build. A variant's values merge over the block's parameters,
after the fields that it clears, so a sweep states only what changes; every
variant keeps the block's requirements (see "What a use requires of a block is
data"). A variant that changes a child's fields places a variant of the child
that the sweep makes (`children`), so that no cell is undeclared (blocks.md, "A
variant may put its own children and verification in place of its block's,
..."). Bazel caches and schedules the variants' checks, as many at once as
`--jobs` allows, one CPU each, and a solver session is keyed by its request, so
that a variant simulates only the sessions that no variant, block or build
simulated before (netlists_and_simulation.md, "A solver session is keyed by its
request, ..."). A variant's layout is held to the electromigration limits as the
block's test holds it, and its `em` column counts the nets' layers over their
limits, as `match` counts the rules that the matched groups fall short of: a
sweep reads neither the block's `known_violations` nor its target's `unchecked`,
so it counts the block's listed shortfalls too, and a spec that declares no DC
state and no activity reads `-`. The in-process sweep, `:<block>_sweep`, a
binary of every block's that checked each variant in a worker process of its
own, its sessions shared within its run, went at the proposal's step 3, with its
sweep file, whose `clear` of a required field that its variant set again a sweep
states by its own fields' paths (sweeps.md, "The variants"), and whose variant
could change a descendant deeper than a child, which a hand-written chain of
variants does (sweeps.md, "Children"). *Rejected:* a sweep with its own
conditions or figures of merit, which would drift from the spec; counting the
wires and cuts over their limits (a net's layer that falls short would count
once for each, where `known_violations` lists it once); a decline or an override
in the block's own files alone (decision 2: what an estimate costs takes a run
without it to measure); the in-process sweep kept beside the targets (a second
sequence of each check beside the build's, with a scheduler, a session cache and
a handling of failures of its own, and no remote execution: the proposal's "Not
chosen").

**A sweep has two sign-off columns, as there are two tests: `signoff`, the
checks of a variant's cell and circuit, and `volts`, the checks that read the
electromigration check's pool beside it, each counting the variant's shortfalls
as `known_violations` keys them, with those that the block lists; a
`schematic_only` sweep runs those that need no layout, simulating the pool for
`volts` (decided by the user: proposals/done/signoff.md, decision 8).**
`signoff` is the variant's sign-off checks' report, the block's action's of the
variant's cell and circuit, and `volts` the reports of the checks that read the
electromigration check's pool beside it, each the block's check's action, of the
variant's pool, which its electromigration check's planner plans and its
readings' action reads once for every check, so that no check simulates again; a
pool that fails is the failure of each report that reads it, which the sweep's
reader attributes ("A sweep of Bazel targets writes its table ..."). ledare.bzl
gives the table program each check of `_POOL_CHECKS` but the one that plans the
pool (`--pool-check`), whose report's shortfalls the tests' program counts by
the check's key (`reading counts`, signoff/reading_tests/counts.rs, run as a
process); the sweep's record has a field of each report, named by the check's
key, with the report's cell, process, error and why it had nothing to measure;
so a check that joins `_POOL_CHECKS` and the mode joins `volts` with no change
to the sweep's code (signoff.md, "The checks that read the electromigration
check's pool, ..."). Each column counts as `em` does: a hazard's item for
`signoff`, which the answers program's mode counts (`answers_reading counts`,
signoff/answers_tests/counts.rs), as the tests' program's mode counts
`symmetry`'s measured rules and `matching`'s rules, so that the sweep imports no
sign-off check's judge (its spec summaries still read the spec test's
ledare/spec/reading.py); for `volts` a resistor, a net, and the voltages by the
node and the cause that put items over their figures, as a block lists them
(signoff.md, "A switching block lists each node that its activities kick past a
rail, ..."), a small set that covers them, as
signoff/voltages/voltages_words.rs's `cover` chooses it, and by its item an item
that no node puts there. `volts` holds the voltages to the block's own figure
for a class's transients where it gives one, as its voltage test does, an item
within it counting no entry (decided by the user on commit ca077a802): the
sweep's entry of its PDK builds the block's extracted transient figures, from
its exceptions file, which its reader and `<name>_all` read ("A sweep's entries
of the sign-off are one for each key ..."), and the voltages' function of their
shortfalls holds the report to them as the test does (`voltages_reading::hold`),
which leaves the report as it was, so that the record keeps what the check
measured. So the column counts against what the block's voltage test holds the
voltages to, the block's own figure included, and counts what the block lists: a
listing accepts a shortfall, which the column still counts, where a figure says
what falls short. A sweep's variants take the figures of the target whose sweep
it is, as they take its spec: a block's, or a `ledare_variant`'s, which states
its own and doesn't inherit its block's (blocks.md, "A variant is made from its
block's target, ..."). What the block takes of Ledare's estimates of a check's
figures the sweep doesn't get, as before (its extraction's files of the kinds of
estimates that an action reads hold none of them): `volts` and `signoff` count
against the estimates whatever the block declines or overrides of them, which
the user left as it was in choosing that `volts` hold the block's own figure for
its transients. A column reads `-` where nothing was measured: no check of it
ran, as the PDK answers each unchecked, or, for `volts`, the spec declares no DC
state and no activity; as neither reads `known_violations` or `unchecked`, each
counts what the block lists. A sweep without layout, which draws none, runs the
well bias, which reads the circuit, and the checks that read the pool but those
that read the drawn cells ("A sweep of Bazel targets without layout, ..."), so
that a screening sweep of sizes and bias meets the voltage figures before any
layout. With a layout, the columns simulate nothing more than `em`; a sweep
without layout, which runs no `em`, simulates the pool for `volts`, which
proposals/done/signoff.md's step 9 measured of the in-process sweep's
`schematic_only`, a cost that the user approved with Commit 8172e1ee7
(2026-10-31), which could be revisited. *Rejected:* one column for both, a
verdict a variant (decision 8: it doesn't say whether a shortfall is drawn or
simulated); leaving the cell's checks out (they cost a variant milliseconds); a
sweep without layout that runs `volts` only where its file asks (a screening
sweep would meet the voltage figures only where its author knew to ask, where
decision 8 has every one meet them); one that runs the DC states alone, or only
the use's supply against each class, which simulates nothing (it leaves the
activities' excursions, which the switching blocks list, unmet before layout,
and reads as a pass where it checked a part); `volts` left out of a sweep
without layout (the voltage figures met only after layout, which decision 8
rejects); counting the items over their figures, as each test names them with
nothing listed (8 for the inverter on gf180mcuD, where 2 nodes put them there:
as counting `em`'s wires, above); the sweep's own code of each check (it would
drift from what the actions run); each check's program run in process, as commit
8172e1ee7 ran it, of files that the sweep wrote of the variant's circuit and
cells and a command line that it built as ledare.bzl builds the action's, the
program building the variant's spec again (two places knew the command line,
which a build check guarded for the parent's children alone; the checks took
0.10 s a variant of the inverter on gf180mcuD and 0.16 s on sky130A either way);
each check simulating its pool in process through the run's shared sessions (it
planned and read the pool again for each check: 0.85 s a variant of the inverter
on gf180mcuD, where reading the variant's plan took 0.11 s); each check
simulating the pool again where it failed (each of them would wait out a hung
session's timeout, an hour); a list of the checks in the sweep (a check that
joins `_POOL_CHECKS` would have to join it too).

**A sweep of Bazel targets without layout, `ledare_sweep`'s `layout = False`, of
a block with a layout or without, draws none of its variants' layouts: their
spec checks before layout, as every block's, read none of the layout, and each
has a circuit-only sign-off of the circuit from its schematic (the lead's
decision 11 on proposals/done/bazel_sweeps.md; its step 1; the user's decision
of 2026-12-06).** It took the place of the in-process sweep file's
`schematic_only`, which went at the proposal's step 3 (sweeps.md, "Without
layout"). Its variants, and their child variants, are variants without a layout
(`ledare_variant`'s `layout = False`; blocks.md, "A variant is made from its
block's target, ..."), whose LedareBlockInfo has none and whose targets are a
target's without a layout (signoff.md, "A target without a layout has a
circuit-only sign-off, ..."): none of the layout's targets nor those after it,
so that no build of it draws, a wildcard's included, which builds a sweep's
targets that aren't manual. Its spec check before layout is every block's, which
reads none of the layout and leaves a test that needs the drawn layout, as one
that reads `layout().area` or `.width`, to a check after layout ("A spec check
before layout reads none of the block's layout, ..."), which such a variant
doesn't have: the table names those tests below it, where `schematic_only` drew
the layout for them, and, until the owner's decision of 2026-12-05, a check
`without_cells`, of these variants alone, made them the runner's errors, which
the table listed under "Spec errors". The circuit-only sign-off reads the
circuit from the schematic, `name_<pdk>_schematic_circuit`, which returns
`LedareCircuitInfo` (ledare/layout/layout.bzl), whose block, process and circuit
are LedareLayoutInfo's fields of the same names: the runs of the variant's
circuit-only sign-off reports, `name_<pdk>_circuit_signoff_reports`
(`signoff_reports` of a circuit, ledare/signoff_reports.bzl), the circuit's
sign-off (the sign-off program's `circuit`, as `schematic_only`'s
`circuit_signoff` ran it), and each tool of a circuit's mode that reads the
electromigration check's pool, the checks of `_POOL_CHECKS` whose traits state
`cells = False` (`_circuit_checks`), with the electromigration check's pool
planned from that circuit and its readings, as `_layout_checks` makes them of
the circuit that a layout drew, which is the schematic's too. Those rules and a
pool check's test's arguments take the circuit in the place of `layout`
(`circuit`, `drawn_or_circuit` in ledare/spec/simulation.bzl), and a tool that
reads cells has no run of a circuit alone. Each such attribute is set only where
it applies, so that every other target's attributes and actions are as they
were, which the pool gate and `aquery` of the inverter's and the buffer's
targets showed. The sweep's entries are the spec check before layout and one of
each key that a circuit alone may answer, whose runs' reports are the circuit's
sign-off, as its `signoff`, and each of those checks ("A sweep's entries of the
sign-off are one for each key ..."); its table, given `--no-layout`, has no
column of a layout's checks, and those checks alone count in `volts`. A
variant's own sign-off table and views read no circuit-only report, as they are
a layout's: its LedareBlockInfo has no layout, so that its table's arguments
state no `--layout` (`_signoff_table_arguments`) and its table is a block's
without a layout, rather than asking for the DRC report that it has none of,
which failed each such variant's manual `signoff_table_consistency_test` until
step 3. *Rejected:* the layout's sign-off report alone (decision 6's other
option), which draws the layout; a sweep's variant of a block with a layout that
keeps the block's layout in its LedareBlockInfo and draws none (`drawn`), and
the sweep's `has_layout`, whether its block has a layout, beside `layout`, as
they were until the user's decision of 2026-12-06 (two attributes of one choice
of targets, and a parent's rules took such a variant for one with a layout); a
LedareLayoutInfo without cells in the place of the circuit, on which a rule that
reads cells would fail on a None, where `circuit` names what it is; a table's
column dropped where no variant has its report, which a drawn sweep whose every
DRC report failed to build would lose with its `error`.

**A sweep of Bazel targets checks the spec's tests that its `tests` names alone,
`test_<name>`, by the runner's `--test`, which its variants' spec checks' pools
plan with and their reports report with (proposals/done/bazel_sweeps.md, step
2).** It took the place of a sweep file's `tests`: `_sweep_variant`'s `tests`
reach `_block_checks`, which only a sweep's variant may give them, and the
pool's `tests` (`spec_simulations`), whose first round's `spec_runner plan`
takes `--test` for each, as does each shard's `spec_runner report`, from the
pool's `RunnerPoolInfo`. The runner selects them after it reads and checks the
bench and the spec, as `ledare.spec._runner`'s constructor does, refusing a name
that the spec doesn't have with its tests' names; in its `main.rs` alone, as the
crate's library is in sign-off's planners and readers, which a change of it
would rerun. A pool that names none plans every test, with the same arguments as
before. The sweep refuses a name that isn't `test_<name>`, or one given twice,
when its BUILD file loads; the variants of children that it makes check every
test of their own, which `tests`, of the swept spec, doesn't name. *Rejected:* a
verification of the tests in question (`verification`), which a sweep can still
give, as the only way (a spec file to write for each selection, where a sweep
file named them); selecting in the report alone (every test's sessions would
still be simulated).

**A sweep of Bazel targets writes its table and its record with a Rust program,
ledare/sweep/sweep_table.rs, the bytes that sweep.py's `table` and Python's
protobuf write of the same record (decided by the user on 2026-12-02:
proposals/done/bazel_sweeps.md, step 3).** `<name>_all`'s action and the reader,
`<name>_table`, run it; it assembles the record as the Python did, attributes a
build's events by the same rules (proposals/done/bazel_sweeps.md, "The table"),
and renders with the crates that sweep.py's helpers wrap: the words of the spec
reports' records (`reading::words`), the merge of a check's shards
(`reading::merges`), the prefixes of quantities and Python's formats. It counts
the `em`, `sym`, `match`, `signoff` and `volts` columns by the tests' programs,
run as processes on a file of each report, as the Python did, so that it links
no check's judge. It reads the spec reports' shards and the manifest in the text
format by a reader of its own over sweep.proto's descriptors, which writes the
message's wire bytes, and writes the record directly by `reports::text_format`
over those same descriptors (`POOL`), once `entry_type` was fixed to find map
entries in messages past the first message in a file (replacing step 3a's
temporary plain-message `TEXT_POOL` workaround with byte-for-byte identical
sweep records). Its tests are the Python's cases, and the readers' and the
tables' bytes were held to the Python's on every fixture sweep, the attribution
fixture's event file and the unit tests' events before the Python went.
sweep.py's `table` went with the in-process sweep at the proposal's step 3: each
record that its tests rendered, with the table that it wrote, each column that
they read, each quantity's words and each count's, recorded from the Python, are
the crate's cases (in_process_tests.rs), the bytes and words that it gave.
*Rejected:* linking the judging crates (a judge's every change would rerun every
sweep's table action, and the table would carry what the tests' programs keep
apart); buffa's `text` feature for the text format (it rebuilds every crate of
buffa's, and with them every Rust action).

**A sweep of Bazel targets' record names each variant's own target and the
digest of its parameters, by which a reader holds what it is given to the
variant (the review of proposals/done/bazel_sweeps.md's step 3).** Each
variant's `target` is its own label, `//<package>:<sweep>_<variant>`, which the
macro gives `<name>_all` and the reader (`--target`) as the variant's `block`,
the string that its spec reports name, so that the datasheet holds both spec
reports to it exactly, and to the sweep's block in an in-process sweep's record,
which names none. Its `parameters_sha256` is the SHA-256 of its merged
parameters on the process, `<variant>_<pdk>_parameters.binpb`, the file that its
checks were built from, which each variant's entry `parameters` gives the table
program as it gives a report, so that `<name>_all`'s action and the reader of a
build's events read it alike, and a failure of the merge stays the variant's
own. The reader holds the bytes that it reads of the file to the digest and the
length that the event file records of the build's (`parameters_files` in
events.rs), and the record takes the SHA-256 of those bytes, so that a file that
a later build replaced at its path is its entry's failure rather than another
digest. Bazel writes the digest by the build's digest function, its startup
option `--digest_function`, which the options' event names: of SHA-256, its
default, the reader compares the digest and the length; of another, as BLAKE3,
whose digest no crate of the reader's computes, the length alone, rather than
refuse every file of such a build; `<name>_all`'s action hashes the file that
Bazel gives it, and the reader of an event file that records no digest, the
bytes at its path. The tools hash and parse one read of a given file. The entry
is no report for the reader's rule of a variant that failed whole (`NOT_REPORTS`
in events.rs), so that a variant whose parameters built but whose own target
failed before any report did, its requirements' merge or its analysis, still
fails whole, its error once; the StrongARM's and the current DAC's
characterization tools hold a given `--parameters` to it before they measure,
and to the parameters that an in-process sweep's record embeds, as the record's
LVS report binds the GDS and the extraction but not the parameters, which the
benches read too. The fields change only the sweeps' records, not their tables.
*Rejected:* the variant's target by its name's suffix (an unrelated target of
the variant's name passed); the parameters in the record as text, as the
in-process sweep wrote them (every record would carry every variant's
parameters, which its own targets hold); the parameters' files as the reader's
data (`bazel run` of the reader would build them, and fail where a merge did,
which the reader must run to report); a digest of the decoded message (a file's
bytes are what a tool is given).

**A sweep's entries of the sign-off are one for each key of the PDK's list that
it tabulates, each projecting the report of the run that answers it or saying
the key's status, beside one entry of its PDK, so that its reader depends on no
`PdkInfo` (proposals/done/pdk_packages.md, "Sweeps"; step 2's 2.10).** The keys
are named when the BUILD file loads, as entries are targets: `_SWEPT_KEYS` in
ledare.bzl, the 25 keys that the toolbox's tools answer today, every key of the
sign-off but Ledare's invariants, whose reports keep entries of their own
(`lvs`, `extracted`, `symmetry`, `matching`), and of a sweep that draws no
layout the 19 that a circuit alone may answer (`_CIRCUIT_KEYS`: not DRC's, nor
those of the pool checks that read the cells or plan the pool). Each variant's
`<sweep>_<variant>+<key>_entry` (`_sweep_key_entry_test`, `sweep_entry_name`),
`+` parting the variant from the key, as no variant's name holds it and a key
may end in another after a `_` (`source_tap_distance` and `tap_distance`, so
that the variants `x` and `x_source` would name one entry), writes, at analysis,
its own file, `<entry>.txtpb`, a `SweepKey` (sweep.proto) of the key's status on
the variant, from its sign-off reports' provider (`LedareSignoffReportsInfo`),
and the run that answers it, by its tool's label, its keys, its report's path
and the field of the record that it fills, its family's where it is the family's
run (`families`); its default outputs are that file and that run's report alone,
so that a failed run fails the entries of its own keys alone, `drc`'s and
`antenna`'s both, and an entry's failure is its one run's. As the keys are named
when the BUILD file loads and the PDK's list at analysis, each variant's
`<sweep>_<variant>+_runs_entry` (`_sweep_runs_entry_test`, its check `_runs`,
which no key is, as a key begins with a letter) builds, by the same file, every
run of the sign-off reports that no key that the sweep tabulates answers, as a
PDK may answer the sign-off family under `custom_geometry` alone, or the
voltages' family, or a second voltage tool, under `supply_voltage` alone: so
that the sweep builds every run, whatever the PDK's keys, and no run's failure
goes unseen. A key that no run answers (`unlisted`, unimplemented, held by the
block's spec, or `not_run` of a tool without a circuit's mode in a sweep without
layout) is a status entry, its file alone: the reader takes an entry that builds
no run as no report, as it takes the parameters' entry (`NOT_REPORTS` in
events.rs), so that a variant of which only such entries built and whose own
target failed fails whole, its error once; and, where the PDK's entry built,
which names every run, and no run fills the field that the key names, of those
whose report holds why a check had nothing to measure (the pool checks' and the
electromigration check's, `CARRIED` in record.rs), carries an unimplemented,
spec-held or unlisted status there, as its process and "gf180mcuD lists it as
unimplemented: <reason>" in its `unchecked`, which the table reads as no result,
`-`; a `not_run` status, and a key of no such field, carry nothing. The reader
and `<name>_all`'s action place each report by its run's family, by those files
alone (`record::by_field`), never by the key's name, so that no report is read
as another's message and the record and the table keep their formats: each field
holds its run's report once, though two keys' entries built it, found among an
entry's files by its path; where an entry's own file didn't build or can't be
read, by the one run that the PDK's entry, or another variant's, names of it,
and where none does, the report is left out, never placed by a guess, and named
by its path with why, on one line under `reports of <key>` in `check_errors`,
which the table's list of check errors shows, and the reader goes on; a report
that an entry of the sign-off that failed built, which Bazel names in the
entry's incomplete output group, as a run's beside one that faulted, goes as any
other, whether or not the events name the entry's own file, where an entry of
another kind, as a spec check's of shards, shows its failure alone, as before.
Which entries are the sign-off's, a key's or the other runs', the manifest says,
by their checks (`record::is_signoff`), never what the events name of them. Each
file that the events name of an entry, its reports and its own file alike,
whatever else they name of it, is held to the length and the digest that they
record of it, as a variant's parameters' file is, by the build's digest
function, SHA-256, SHA-384 or SHA-512; a file whose event records no digest, or
of another function, as BLAKE3, which no crate of the reader's computes, can't
be verified, and is refused with why, never taken by its length alone. So a
report that a later build put at its path is its entry's failure, with why, not
the build's report. The reader parses only bytes that it holds to the digest,
and holds one file's bytes at a time (`record::Loaded`): an entry's own file it
reads once, holds to the digest and parses of those bytes when it reads the
events; a report it reads in pieces and hashes then, keeping none of its bytes,
and reads again when the record parses it, the report, the parameters' digest,
the estimates or the figures, holding those bytes to the same digest before it
parses them and keeping only what the record needs of them, so that a report
that a later build replaced in between is its check's failure, never its report.
`<name>_all`'s action reads each file that its arguments name when the record
parses it, so that a report that two keys' entries name is read once. An entry's
own file, its file of its runs, that can't be read, isn't the build's or that
the events don't name is a diagnostic of the entry's, `entry of <key>` in
`check_errors`, never a run's failure: the PDK's entry names each run's report's
path after a variant's prefix (`SweepRun.stem`, of `signoff_runs`, as the
sign-off reports name it), so its reports are placed by their paths and its
runs' status decided as ever, and a report that no file names is a diagnostic
too. A run of an entry failed if and only if its report isn't among the files
that the entry built, by their paths in its own file or the PDK's entry's: that
is its status, decided from what built alone, so that a failure that two runs
share, as their pool's planned answers', fails both, and no run that built
fails, whatever failed action the build names. Each failed run's failure is in
the field that it fills, never in another run's, its words the failed actions of
the entry's sign-off reports target (`reports` in its file) whose outputs begin
with its report's stem (`<prefix>_voltages_`, `<target>/<key>/`), where any do,
else the entry's whole failure: an action refines a failure's words and never
decides which runs failed. A failure that no field holds goes in `check_errors`
under a name of words with a space, which no field and no key holds, so that the
table never reads it as a field's column's: a run's that fills no field,
`run of <keys>`; several runs' that nothing tells apart, `runs of <keys>`
(`custom_geometry and supply_voltage`); a status entry's, which builds no run,
`entries of <keys>`, where no other entry of the variant says it; an entry's
whose runs no file names, `entry of <key>`; and its reports that no file places,
`reports of <key>`. The sweep's `<sweep>_pdk_entry` (`_sweep_pdk_entry_test`)
writes a `SweepPdk` from the block's provider: the block's own label, each key's
status, words and run as its variants' sign-off reports answer it
(`signoff_runs` in ledare/signoff_reports.bzl, which the reports' rule runs
too), the runs that the entries of the other runs build, and the keys that the
PDK lists and the sweep doesn't tabulate; and its default outputs hold the
block's figures for its transients. The reader's arguments name the block by the
label that the sweep gives, as a string, and no file of the block's
(`_sweep_reader_arguments`), and the reader reads the PDK's entry by the build's
events, where it built, for the block's own label, as of a block named by an
alias, the figures that `volts` counts by, and the fields of failed keys; where
it didn't, the record's `pdk_error` and a line under the table say so, each
failed key's entry is named by itself and `volts` counts by no figure.
`rules_for_tests.sweep`'s stand-ins of a variant's sign-off reports are by the
record's field, which a key's entry whose run fills it projects. With the
per-report entries went the sign-off reports' transitional runs of a report
family that the PDK's list answers by no tool, and with them the one exception
to every sweep's record keeping its bytes: gf180mcuD's records hold the
high-voltage wells' and the preferred resistor currents' status, its process and
words alone, where the transitional run's report held its cell, declared states
and well count, which nothing reads; every sweep's table is the same bytes, and
every other byte of each record. *Rejected:* an entry of each report, by run,
which keeps the count of entries but ties the sweep to the toolbox's grouping
when the BUILD file loads (the plan's choice, after the design's text); the
key's run in the manifest (written when the BUILD file loads, it can't know a
run); the reader reading `PdkInfo` for the words, the statuses or the figures
(an analysis failure of the PDK would keep it from reading the build's events);
a field of the record for each key's status (every record would change, and the
table has no place for it); keeping the transitional runs for sweeps (each ran a
check that the PDK says nothing checks); the block's label from its provider in
the reader's arguments, or from the sweep's label alone in the record (the first
depends on the block, the second names an alias, as estimates_test's
`parent_elsewhere`, where the record names the block); the figures in the
reader's runfiles, as before (`bazel run` of the reader would build the block's
extraction, which may be what failed); `_` between the variant and the key (two
variants named one entry); the entry of a key that names a field building that
field's family's run too, under another key (it left runs of keys of no field's
name unbuilt, as the sign-off family's under `custom_geometry`, and a fault of
one of its two runs marked the other's field, as a voltage tool's under
`supply_voltage` marked a geometric run's under `voltages`); an entry of each
field of the record (eleven more targets a variant, and a run of a key of the
PDK's own that fills none still unbuilt); placing a report or a failure by the
key's name where no file names its run (a geometric report given under
`voltages` was read as a voltages report, and aborted the reader); a failed
entry's reports left out, its failure every run's (a faulted voltage run hid a
geometric run's report that built); a file taken by its length where its
digest's function is none that the reader computes (a BLAKE3 build's report
replaced by another of the same size was recorded as the build's); an entry's
files held to their digests only where the events name its own file, or a failed
entry's read only then (a report that they named without its entry's file was
taken unverified, and a failed entry of the other runs' healthy report was left
out, both its runs failed); a file taken where its event records its length and
no digest (a report replaced by another of the same size was taken as the
build's); a verified file read again by its path and parsed unchecked (a file
replaced between the check and the parse decided which field a report filled, or
was merged as the build's); every report's bytes held from the reading of the
events to the record's (the reader's peak memory grew with the sweep's reports,
to 570 MB of twenty files of 25 MB, where one file's bytes at a time peak at 35
MB); a report that no file places named under its entry's name (the table's list
of check errors shows each one's last line, which was the entry's other words);
an entry's own file that isn't the build's as its runs' failure (a key entry
rebuilt with another title marked its healthy report `error`); which runs failed
decided by the failed actions' outputs (a failure of the planned answers that
two runs share named the one's outputs alone, and hid the other's); reading what
a failed spec check's entry built (a passing shard showed its value as the
worst, where its failed shard made the cell `error`); a fieldless run's failure
under its key alone in `check_errors` (under `voltages` the table read it as the
`volts` column's failure); a field of the record apart for such failures (every
record's format would change).

## Area, power and delay

**A spec bounds the area drawn from the block's layout.** A sweep or a search
ranks the variants that a block's intent allows by its spec alone, so the spec
states what a variant may cost as well as what it must do: without a limit on
area, the biggest variants tend to win ([sweeps.md](../../sweeps.md)). A block
without a layout has no area to bound until it has one (below). A spec test
reads the layout's size, `layout().area` and `layout().width`: the area and
width of the cell that the block's layout draws from the spec's parameters, its
bounding box over every shape, pin and placed block, which is what a parent
places and what a sweep's table gives as its size. They are quantities, the
width in m and the area in m^2, which the block under test carries
(dut/block.py's `layout_size`), and which a spec limits like any other figure:
`at_most(layout().area, r().max_area, label = "area")` (see "A measurement gives
its figures as quantities, ..."). The margin is then in the report, the sweep's
table and the datasheet, where a search sees it as it sees the others. The spec
check after layout reads the cell that the block's layout action drew
(`name_<pdk>_layout`, which writes the layout's cells as data beside its GDS)
rather than drawing the layout again: the check and the planning of its
simulations take the cells as an input of their actions, and the runner makes
the cell from them the first time a test asks, once, for its size or its
fingers' places (see "A block under test carries the places of its fingers,
..."); it parses the cells when it starts, to check that they are the block's
schematic's module, but tests that don't measure the layout don't wait for the
cell to be built from them. The check before layout reads none of the layout,
and leaves a test that reads the cell's size to the check after layout, which
alone judges the area ("A spec check before layout reads none of the block's
layout, ..."): so a block whose layout outgrows its limit fails its spec test
only after DRC, LVS and extraction, which the check after layout waits for; a
sweep's variants are checked by their own layout actions, as a block is, and a
sweep without layout, which draws none, judges no area. A layout that can't be
drawn (a `LayoutError`) fails its layout action, and with it every check that
reads it, the golden, matching and sign-off checks and the spec check after
layout, which fail to build, the action's error saying whose layout it is, but
not the spec check before layout. A layout is drawn once, in its action, not
again in every check and planning action that measures it, each of which took
half a minute for the folded cascode, whose picture derived its gaps in 40
lowerings then (19 since Commit b4b63650e). `ledare/tests/layout_size_test`
checks that `ledare_block` gives the layout's cells to the check after layout,
and none of the layout to the check before it, which builds and passes for a
variant whose layout can't be drawn (`gapped_pinned_zero_gap`, of a test's
sweep, `rules_for_tests.sweep`, whose targets that read the layout are `manual`,
so that no wildcard draws it; its test draws it in process, refused). The
datasheet and the sweep's table raise a prefix to the power of its unit's first
symbol, which the prefix belongs to, so that 4.3e-10 m^2 reads 430 µm^2 and 1e-4
A/V^2 reads 100 µA/V^2. *Rejected:* the check before layout reading the cells
too, as it did until the owner's decision of 2026-12-05 (above: it made every
schematic check and its planning wait for a draw of minutes, and fail where the
layout didn't draw, so that two downstream projects, one whose pinned gaps a
resizing broke and one whose procedural layout didn't draw yet, could check no
schematic, and built costly workarounds); an area check of the cells alone,
before DRC, LVS and extraction, beside the check after layout (a third check,
which the change that took the cells from the check before layout left for
later); the runner drawing the layout in the test's process, with the layout
generator that `ledare_block` names, as it did, so that a layout that can't be
drawn fails only the tests that measure it, and a spec without a test that
measures the layout doesn't wait for it (each check and planning action that
measured it drew it again, half a minute each for the folded cascode, after its
layout action had drawn it: compute spent in every run in which the layout
draws, the usual case, to keep the other tests of a layout that doesn't, which
its layout action reports anyway, running); the checks after layout reading the
cells, and the check before layout and its planning drawing in process (the same
draws again, if fewer: the folded cascode's first planning round took 27 s,
though the 9 of the 17 blocks' specs that have no gradient test planned without
drawing); reading the cell's size from the GDS (the action writes the same cells
as data, which a check reads without a GDS reader, with the fingers that the
places need); a limit declared as data on the spec, which the framework checks
(an area is a measurement like any other, and specs are tests that record
expectations; see "Specs record expectations at declared conditions": the
limit's value is a requirement, data, but the spec checks it); the area of the
devices' gates or diffusion (a parent places the cell, and the devices' area
follows from their sizes, which the schematic has); the cell itself for specs
(they need only its size, and would depend on the layout library's types); area
in µm², as layouts are discussed (every other measurement is in SI units, and
the reports' prefixes would apply to µm again: a block 2000 µm wide is not 2 kµm
wide).

**A spec check before layout reads none of the block's layout, and leaves each
test that needs the drawn layout to the check after layout, which judges it: the
test is Unchecked before layout, neither planned nor judged, and the report
names it (the owner's decision of 2026-12-05).** A target with `pex_overrides`
is the one exception, for the layouts of blocks below it: its check before
layout still reads none of the target's own layout (which it does not draw,
leaving area and gradient tests Unchecked), and reads each extracted block's
layout only through its `BlockUnderTest` file
(`<child>_block_under_test_files`), while every target without them reads no
layout actions at all. A test needs the drawn layout where it measures a
population of the gradients' cases, which shift each finger by its place in the
drawn cell, or where an expectation reads the cell's size, `layout().area` or
`layout().width`; a read of the wiring's coupling, `layout().coupling`, needs
none, as it is 0 of every aggressor before layout. `_block_checks` gives the
check before layout no `layout`, and its block under test no `--cells`, so that
it has no area and no fingers' places; the pool's rule gives the runner's
planning and reports `--defer-layout` where the check reads no cells
(`defers_layout` in ledare/spec/simulation.bzl), and the runner leaves those
tests out whole (`plan::needs_layout`, `checked`), after `unsimulated`'s kinds,
with which it composes: a test that `unsimulated` leaves out waits for no check.
Each shard's report names every test that it leaves, with its expectations'
labels, as the spec writes them, and why (`SpecReport.left_to_layout`), so that
a table can give their rows without the other check's report, and a merge of the
shards holds them alike. The spec test prints a line of each, Unchecked, and
passes, a check that leaves every test so too, as of the many fixtures whose one
test is their area's; `unsimulated` that leaves no test is still the error that
it was; `--test` prints only the selected tests that it leaves. No reader
promises a check after layout that it can't know of, as a sweep's variant
without layout (`layout = False`) has none, though its block has a layout and
its check before layout leaves its area's test out like any other: the words
that every reader shares (words.rs, `describe_left_to_layout`) say that the test
"needs the drawn layout, which a check before layout doesn't read", as the spec
test prints them, which reads one check's reports and knows of no other. A
reader that knows the target's checks says which judges the test: the sign-off
table by its `--layout`, which a target without a check after layout lacks, its
Spec line saying that the tests "wait for the check after layout", lowering no
rating, or, without a layout, that they are unchecked "as they need the drawn
layout, which this target doesn't draw", which rates it Unchecked, and in either
case what each check judged, never "All 0 expectations met" nor "before and
after layout" of expectations that the check before layout didn't judge; the
qualification table and the datasheet by whether their reports hold one after
layout of the PDK, the row's cell before layout "Unchecked: left to the check
after layout" beside the figure after layout or "Unchecked: no layout is drawn",
and why below the table; a sweep's table by whether the sweep draws its layout,
below it, where a sweep without layout listed its area's test among its spec
errors; and the verification view by whether its page holds the check after
layout, the line's Worst before layout "after layout", or on the page before
layout alone, which can't tell, "needs layout", with a note. The cap on a PDK's
supplies is one note of the tests that either check caps, as a test left out
before layout is capped only after it (words.rs, `merged_supply_cap`). The
spec's checker refuses a test that reads the cell's size and measures anything,
so that leaving a test out loses no measure with it: the size is a test of its
own, as every block's area is. A target without a layout, a block's or a
variant's with `layout = False`, leaves such a test out of its one check too,
Unchecked, which the readers that know its checks say it doesn't draw, as a
sweep's variant without layout did first: a variant without a layout of a block
with one shares the block's spec, whose area's test is no mistake of its (the
user's decision of 2026-12-06). No action of a layout is reachable from the
check before layout, its test, its reports, their simulations, its arguments or
its reports' text test, which `ledare/tests/layout_size_test`'s
`measured_prelayout_actions_test` holds by an aspect over their actions'
mnemonics (//ledare:layout_actions_test.bzl), and its `gapped_pinned_zero_gap`,
a sweep's variant whose layout can't be drawn, which its `gapped_pinned_test`
draws in its process, refused for its pinned gap, builds and passes the check
before layout that `_block_checks` declares for it, leaving exactly `test_area`
with its label `area` to the check after layout; `_spec_check` refuses a
`layout` without `extraction`, so that a block's own check before layout can't
read the cells again, which only a test's own check of a block under test of its
own does (`rules_for_tests.spec_check_report`). The cost is what was checked
before layout: the area only after DRC, LVS and extraction (above), and the
gradients' figures of the schematic at the drawn places, which the StrongARM,
the resistor preamplifier, the double tail, the low-offset OTA, the
preamplifier, the folded cascode, the mirror bank and the current DAC gave, now
only after layout, from the extracted netlist (the low-offset OTA's comparison
of its quads with a plain pair before layout, finding 10, takes its own checks
of the gradient test, whose block under test reads the cells:
`ota_low_offset_<pdk>_quads` and `_plain_pair` in blocks/ota/BUILD.bazel).
*Rejected:* the check before layout reading the cells (every schematic check of
a block with a layout and its planning waited for the draw, minutes for the
larger stick diagrams, and failed to build where the layout didn't draw, so that
two downstream projects, one whose pinned gaps a resizing broke and one whose
procedural layout didn't draw yet, had no schematic check and built costly
workarounds); recording a draw's failure as data, as an error of the tests that
read it in the check before layout (the check would still wait for every draw,
and fail where the layout's action itself failed rather than recorded its
failure); the tests left out by a flag of the BUILD file, as `unsimulated`'s
kinds are (what needs the layout follows from the spec, which the runner reads,
and a flag could go stale); a report without them, the tables reading the spec
(every table would read the spec again, where the runner, which leaves them out,
says which); leaving out only the expectations that read the size, rather than
their test (a test that measures is the unit that a check plans, and a test of
its own costs the spec nothing); a test that needs the drawn layout the runner's
error in the report of a target without a layout, as it was of a block without
one until 2026-12-06 (a variant without a layout of a laid-out block, whose spec
is its block's, would fail on its area's test, and a block without one isn't
told apart from it at the runner).

**`pex` states how much of the extracted wiring a target's simulations after
layout have: one setting for all of them, the full extraction by default, and
recorded in the report.** It is an attribute of `ledare_block`, `ledare_variant`
and `ledare_sweep`: `"full"`, `"reduced"`, `"aggressively_reduced"`,
`"capacitance_only"`, or `"none"` without a layout. The mechanism and what it
was measured to change are in [rc_reduction.md](../rc_reduction.md).

- **Where it acts.** A post-layout pool whose block states a reduction builds
  the block under test of the full extraction, plans the first round on it to
  find the nets that its loop breaks cut (`spec_runner breaks`), and reduces the
  cards with those nets' wires whole (`//ledare/spec/dut:reduce`). Every later
  action reads the result as it reads any block under test. A block under test
  that a test makes itself (`dut_module` of `rules_for_tests.spec_check_report`)
  is simulated as the test makes it, since it can be a circuit of its own rather
  than the block's extraction. A pool at `"full"` has none of these actions, and
  its keys are what they were. A break is held to the full extraction, since
  joining contacts could make a cut where the layout has none.
- **What reads the full extraction at every level:** LVS, DRC, symmetry, and the
  layout's area and coupling that a spec reads. They judge the layout, and on a
  reduced copy they would partly judge the reduction.
- **What it is recorded as.** `SpecReport.pex` has the stated level, the level
  used and both sizes, and `SpecReport.resting` says what the netlist rests on,
  which the sign-off table quotes after its rating, and a look says how far its
  wiring was reduced in its listing and its tables' metadata. A guideline that a
  limit of the spec holds says it too, as a supply's drop is of the resistance
  that a reduction approximates. A target may sign off at a lower level, as its
  owner chose that in its BUILD file; what it may not do is sign off so without
  saying it. A block too small to reduce rests on nothing.
- **One setting, not one for the spec and one for sign-off.** The checks that
  read simulations of the DC states and the activities, as electromigration and
  the voltages, simulate the netlist that the spec check does (signoff.md,
  "Sign-off simulates the netlist that a target's spec check simulates after
  layout ..."): a level that is good enough to sign off a block's behaviour is
  good enough for its voltages. A second attribute can be added, by default the
  first's value, if their costs come to differ so much that it is needed.
- **`"capacitance_only"` joins each wire into one node, and is offered though it
  can't judge a layout.** It hides every drop and delay of a wire's resistance,
  and the damping too, so the guide says what not to use it for. It is for a
  target whose layout isn't what a check is for, as an example block's or a
  flow's test: it is the fastest level with a layout, and its error has one
  stated cause, where a fit's depends on the fit. Commercial extractors offer
  the same choice, of the capacitance alone. A limit on a supply's drop doesn't
  hold the PDK's guideline on its wiring at this level, which the sign-off table
  then leaves Unchecked, since no wire has a drop. It always applies: a block is
  never too small for it, as its meaning isn't a saving. The two fits stay, as
  the fastest levels with the wires' resistance.
- **The default is the full extraction,** though commercial extractors commonly
  reduce mildly by default. The reducer is new, and saves a fifth of the time on
  a large converter. A variant doesn't inherit its block's level, so that a
  target that states nothing always has all of its wiring.

*Rejected:* a tolerance in place of named levels (none maps to an error of a
figure); the levels on a sweep alone (a parent's checks need them as targets,
and an agent makes a variant for any other choice of a check); a rule of its own
for a check at another level (a target more to learn, for what a variant with
`pex` is); a resistance below which wires are shorted (a chain of small
resistors adds up, so what is lost depends on how the extractor cut a wire,
where `"capacitance_only"` loses all of it and says so); reducing at extraction
(every reader of the layout would have the approximation); `"extracted"` as the
first level's name (the reduced ones are extracted too).

**A test may narrow its post-layout conditions or Monte Carlo sample count with
`after_layout(conditions = ..., samples = ..., pdks = [...], why = "...")`,
validated pre-layout and recorded in every report.** Large extracted transient
grids (such as `fd_ota`'s 900 `sky130A` post-layout transients, ~10.8 CPU-hours
even after extraction pruning and tuned KLU) can dominate a build while fast AC
and DC tests still run in full, and while another PDK (`gf180mcuD`, 48
CPU-minutes) needs no subset at all. A `test(...)` in `.spec` may declare
`after_layout = after_layout(conditions = ..., samples = ..., pdks = [...], why = "...")`,
requiring a non-blank `why` and at least one of `conditions` or `samples`, and
refusing layout-only tests (`gradients`, `layout().area` / `layout().width`).
Optional `pdks` scopes the subset to listed PDKs (validated via `--block-pdk` on
`spec_runner plan` against `LedareBlockInfo.spec_pdks`, the configured PDKs of
the target that supplied the spec, so a variant narrowed to a subset of PDKs can
inherit a multi-PDK spec cleanly). `conditions` reuses `.spec`'s condition-set
algebra and formulas and is resolved and validated on **both** `SCHEMATIC` and
`EXTRACTED` checks whenever `pdks` matches: non-empty, no repeated authored
conditions (checked before PDK supply-cap coalescing while still merging
distinct supplies that cap to one voltage), every condition present in the full
resolved set, and strictly fewer than the full set. `samples` requires
`2 <= samples <` every Monte Carlo measure's pre-layout count (seeds
`1..=samples`, which widens Ledare's 95% confidence bounds rather than loosening
them); omitting Monte Carlo entirely (`samples = 0`) is refused and left for
later (`unsimulated` remains the mechanism for omitting whole populations). On
`EXTRACTED`, planning and reporting keep each subset condition's original index
in the full resolved list as `<index>` in call IDs
`<test>/<index>/<measure>/<sample>`, so `view/spec` aligns curves, figures,
returned fields, and histograms directly without remapping and renders omitted
conditions calmly as `"not run after layout"` rather than missing/failed errors.
`SpecReport.postlayout_subsets` records each subsetted test's full and subset
condition counts, any reduced sample counts, and `why` (leaving
`measurement.proto` untouched); `merges.rs` verifies all shards agree; and
`words.rs`, `datasheet.py`, `signoff/table/spec.rs`,
`signoff/table/spec_held.rs`, `view/signoff`, `view/spec`, and `sweep/render.rs`
(marking affected post-layout cells with keyed footnotes, naming variants when
not all share a note, and switching the legend to `"checked conditions"`) all
surface it (staying byte-identical when empty). Of a test that reduces over its
conditions (`over`/`per`, proposals/done/spec_reductions.md, step 5),
`after_layout.conditions` keeps the complete `over` slice of every `per` group
that it includes, each group run whole or not at all, or the plan refuses it on
both checks (`groups::whole_after_layout`), and the post-layout check runs and
reports those whole groups' cases alone ("A reduction over a test's conditions
is held at each group of the axes that its expectation keeps, ..."). *Rejected:*
dynamic worst-K selection from the pre-layout report (serializes post-layout
behind pre-layout in Bazel, busts caches on margin ties, and misses
parasitic-only failures); seeded random condition sampling (can miss known
extremes and shuffles caches); spec-wide post-layout overrides (weakens fast
AC/OP tests); flat `postlayout_*` keywords or per-measure
`monte_carlo(..., after_layout = N)` (splits coupled settings and `why`);
PDK-agnostic-only subsets without `pdks` (would narrow fast PDKs like
`gf180mcuD`); and per-test matrix solver overrides (`transient_solver`, dropped
after extraction pruning and tuned KLU made KLU faster than SPARSE on `fd_ota`,
~43 s vs ~68 s per deck).

**A spec bounds power with a fixed limit on what its bench measures.** A block's
power is its supply current where it idles, or for a block that switches the
energy that a cycle takes, which only its bench knows how to set up: the OTA's
bench reads the current of its testbench's `VDD` source, which also feeds the
bias current, and a comparator's depends on its clock and on each cycle's
inputs. A bench integrates a switching block's supply current over a cycle of a
transient (`analysis.integral`), and a clocked block's clocks' too: the charge
that a clock's source drives into the block (`analysis.driven_charges`), which a
driver takes from its supply and returns to ground. The clocks take a sixth to a
quarter of the comparators' energy per decision, and a larger tail would move
more of it there. A block without a supply costs what drives it: the current
that it draws through its ports (the mirrors, the divider), or the capacitance
that it presents (the capacitor array, the RC filter). So the framework adds
nothing for power but the integral: a bench measures it, and the spec limits it,
as `ota_fast`'s `supply_current_budget` does. A limit relative to the
parameters, such as the OTA's supply current within 20 % of its bias current
times 1 + `tail_ratio`, checks that the bias works, not what it costs: a variant
that doubles the bias current passes it. A spec keeps such a check for what it
checks, and bounds the supply current besides. A budget bounds a measurement
from above only, so a measurement that a bench gets wrong, with the sign of a
source's current flipped or an integral's window cut short, passes it, and
silently disables the limit; so where a bench's cost measurement has no other
check, the spec bounds it from below too, by what physics gives: a gate's cycle
takes at least its load's C V², as the supply charges the load once; a
comparator's decision more than its output's load's C V², which it charges or
recharges; the RC filter's input at least its capacitor's plates' capacitance at
the PDK's density. A floor catches a flipped sign, and a window that loses the
load's charge, as a gate's cut short does; the comparators' floor is less than a
tenth of a decision's energy, so a window that misses one of their phases can
still clear it. *Rejected:* the framework measuring the current into the block's
supply ports in every simulation (it would need a source in series with every
supply port of every testbench, and a clocked block's power is over cycles that
only its bench knows); a power limit relative to the parameters (it moves with
the variant it should bound); a clocked block's energy from its supply alone (a
variant would move its cost onto its clocks' drivers, which nothing bounds); a
charge per cycle rather than an energy (the supply's and the clocks' charges add
only where both swing to one voltage, and an energy reads alike for an inverter
and a comparator); for the floors, a unit test of each bench against an ideal
device (a gate or a comparator has no ideal stand-in that its bench's netlist
accepts, and the spec's floor checks the measurement at every condition, after
layout too), or a two-sided limit on the budget's label (a value's margin is to
the nearer end, so where a block takes little its margin would be to the floor,
and a search would read less energy as less margin).

**A block's costs are found by their labels.** A spec labels the limit on its
layout's area `area`, and on its width `width` where a floorplan gives it room;
the fixed limit on its supply current `supply_current_budget`, and on the energy
that a cycle takes `energy_budget`; for a block without a supply, the limit on
the current that it draws through its ports `current_budget`, and on the
capacitance that it presents `capacitance_budget`; and for a block that passes a
supply on, the limit on the drop that its use's current makes from port to port
`drop_budget`, as the power switch's
([writing_a_block.md](../../writing_a_block.md#what-the-block-costs)), so that
reports, sweeps' tables and a scorecard of what blocks cost find them alike in
every block; labels are already the keys by which reports are compared over
time. A label names what the limit measures or costs, never a role: the sign-off
table finds a limit that holds a guideline of the PDK's by what the spec states
with it, its `holds`, as the power switch's `drop_budget` states
`holds = "SUPPLY_WIRING"` (signoff.md, "A guideline of the PDK's that only a
limit of the block's spec can hold ..."). A floor that checks a cost's
measurement has the measurement's plain name, `energy` or `capacitance`, as
`supply_current` is the OTAs' check that their bias works: it is not a cost, and
a search shouldn't read its margin as one. The capacitor array's `width` is at
least the column that it gives the blocks above it, the one width limit that is
a floor. *Rejected:* a field on the expectation that marks it as a cost rather
than a performance (nothing reads it yet, and while specs keep to the labels it
says no more than they do; it can be added when a reader, such as a search that
weighs costs against performance, needs more than the label, as the sign-off
table needed `holds`).

**Every block's spec bounds its power, and its area once it has a layout: from
its use, its design, or what it took.** A search ranks the variants that a
block's intent allows by its spec alone, and without limits on what a variant
costs the biggest tend to win, so every block's spec has them, though no README
gives a block the room that it has in a floorplan, or the converter a power
budget. A block without a layout, which Ledare accepts as work that isn't
silicon-ready (blocks.md, "A block is its schematic, bench and spec, ..."),
bounds its power; its area limit comes with its layout, from its use, its design
or what it took, as any other. Until then a sweep of it ranks variants without
an area cost, which is acceptable for such work. A block without a spec has none
of these ("A block may lack a spec; ...", above). *Rejected:* an area measure
before there is a layout (a second measure, with another meaning than the cell
that a parent places); an area test that a block without a layout passes
(vacuous). A limit comes from the first of these that the block has:

- A budget that its use gives. The capacitor array's column bounds the widths of
  the comparators and the preamplifier, which stand in it; the
  switched-capacitor stage's load bounds the array's capacitance, with its top
  plate's to `vss`, at the load less 100 fF for the wiring between them. Each is
  one value of `SAR_ADC` (`blocks/cdac/requirements/sar_adc.bzl`) that the
  blocks on both sides put into their requirements (see "What a use requires of
  a block is data"), and the giver's spec holds its side too: the array's cell
  is at least as wide as the column, so that a narrower array fails rather than
  leaving the blocks above it a column that it no longer has. Every block on a
  side takes its value: the folded cascode's spec and its alternative's, the
  Miller OTA's, both drive the stage's load. And a gate's load bounds the energy
  of its cycle at twice the load's C V²: the load's, and as much again for the
  gate's own capacitance, the current through both transistors at each edge and
  its wiring. That is a budget, not a rule of fanout. Were a gate's drains to
  have its input's capacitance, one that drives at least that much would have no
  more of its own than its load; but the current and the wiring come on top, and
  the PDKs' devices differ. After layout the limit is reached at a fanout of
  about 1.05 on SKY130 and 1.2 on GF180MCU, by the charge that the input's
  source drives in: 2.6 and 1.6 times the inverter's widths (blocks/inverter,
  "What it costs"). A chain has more capacitance of its own than a gate: a
  buffer's is the second inverter's gates and both inverters' drains, within its
  load's only where each stage has a fanout of at least 1 + √2, about 2.4 (the
  buffer's first has 3.0, and its second 9.2 on SKY130 and 6.3 on GF180MCU). And
  an alternative for a use is bounded by what the block it stands in for took
  when the bound was set: the Miller OTA by the folded cascode's area and
  current for the same stage on GF180MCU, and on SKY130, where the folded
  cascode has no sizes, by the same, for want of its own. *Rejected,* for the
  stage's load: a load of the alternative's own, 2 pF on both PDKs, as the
  Miller OTA first had, to leave room for a larger array on sky130A, where the
  load is 1 pF: its spec then checked a load that the array's spec doesn't hold
  the array to, and a change of the budget would leave it behind.
- The current that its design is for, as its README or parameter file gives it,
  with 10 % more: the OTAs' 30 µA, at which their README compares them, is held
  to 33 µA, and the preamplifier's 168 µA, the folded-cascode OTA's 560 µA and
  the mirror bank's 45 µA likewise.
- Otherwise, what it took when the limit was set, the worst over the spec's
  conditions before and after layout, with a quarter more. That bounds what a
  variant may add: within the quarter it passes as the block does (twice the
  inverter's NMOS passed on GF180MCU in the rows-engine layout that set the
  limit, at 34.2 against 38.3 µm²), beyond it it fails. It also lets a change of
  layout code that makes a cell a little larger pass without a new limit: since
  the golden files came (6fd9f52), no change of the rows engine moved a block's
  cell, and the StrongARM's own changes moved its cell by 16 % (its new layout,
  5fb7514) and 18 % (its pins, commit 2a727628a), both smaller. The limit's
  comment, in the block's requirement files, says that the limit is what the
  block took, so that a search reads it as a budget, not as what a use requires,
  and a change that needs more raises it, with its reason.

[blocks/README.md](../../../blocks/README.md#area-and-power) lists each block's
limits and where they come from. This replaces the rule that a block whose
README gives no context has no limit, under which only the OTAs' supply currents
were bounded. *Rejected:* no limit where no use gives one (a search over such a
block, most of them, lets the biggest variant win, which is what the limits are
for; the objection to limits near what a block takes, that they fail a change of
layout code for no reason that its use gives, is met by the quarter's room and
by the comment that says what the limit is); a copy of the array's width in each
spec of a block in its column (nothing would notice when the array got narrower,
and the copies would still read as the array's width); a power budget for the
converter from a figure of merit, divided among its blocks (no README gives one,
and dividing it is as much a choice as the quarter, and harder to see as one:
the folded-cascode stage alone draws 1.85 mW, 0.72 pJ per conversion step of an
8-bit converter at 10 MS/s); a floorplan made up for the converter, such as a
quarter of the array's area for the comparator (likewise); the comparator's
energy over a conversion against switching the array once, the array's C V² over
its five decisions (0.415 pJ on sky130A at its nominal supply: the StrongARM
takes 0.403 pJ at its worst condition, and the double tail, its alternative,
half as much again as the limit at the nominal condition and 2.4 times as much
at its worst, so the limit would rank the two by a rule of thumb that no use
states); a tenth's room rather than a quarter (a single change of a block's own
layout has moved its cell by 16 and 18 %, and one that grew a cell as much would
fail a tenth; a quarter is as much a choice, with room for such a change); for a
gate's energy, what it took with a quarter more, as for blocks without a budget
(61.6 fJ on SKY130 and 235 fJ on GF180MCU, against the 64.8 and 218 fJ of twice
the load's C V²: about as much, but it would follow the gate's size rather than
what its load asks of it); a factor that states a fanout, such as what an
inverter of fanout 1 takes after layout (about 2.1 times its load's C V² on
SKY130 and 2.2 times on GF180MCU: a number per PDK from one inverter's layout
and models, which would move with them and still read as a rule; twice the
load's C V² is one round budget, and the inverter's README gives the fanout that
it asks on each PDK).

**A delay limit that no use gives is what the block took at its use, with a
quarter more, a stage's too.** It is set as an area limit is (above), after
layout, with the report named in its comment; the worst corner is inside it and
runs are reproducible, so the quarter needs no more room. A stage that is a
variant for a chain's use takes the rule at its load there, as `inverter_x3`
does at the buffer's: a quarter more in each stage is about a quarter more in
the chain, which the chain's own test checks. A stage that is a block's own
target keeps that target's limit, whose rule the parent applies at the stage's
load to judge its use (blocks.md, "Every use of a block depends on a declared
target, ..."). *Rejected:* the chain's whole limit for a stage (it bounds
nothing that the chain's doesn't); a share of the chain's limit in proportion to
the stages' delays measured alone (they don't add up to the chain's, as a
stage's input in the chain is the previous stage's slow edge: on sky130A the
buffer's stages take 210 ps alone and 275 ps in the buffer, whose limit leaves
66 ps over the 214 ps that `inverter_x3` takes in it, about a third, where such
a share let it take 62 % more).

## Monte Carlo statistics

**A statistic of Monte Carlo samples is checked by its one-sided 95 % confidence
bound, not its estimate.** Samples are reproducible, but a spec bounds a
statistic of few of them as if it were exact: the preamplifier's 3-sigma offset,
11.1 mV after layout from 50 samples against 15 mV, became 14.07 mV after a 15
nm gap change that redealt them, a margin of 6 % inside the 10 % by which a
standard deviation of 50 samples is known; its three runs pooled put it near
12.3 mV. So a test reduces samples with `sigma(...)` and `mean(...)`, which
return an `Estimate`: the estimate, its bounds below and above at the
confidence, and n, which scale, shift and take an absolute value as the
statistic does (`3 * sigma(offsets)`, `abs(mean(offsets))`,
`3 * sigma(ratios) / target`), and their samples' unit, the samples being
quantities (below). The core checks the bound towards the limit: the upper for
`at_most`, the lower for `at_least`, and for a range the one nearer its end. A
standard deviation's bounds are the chi-square's of n - 1 degrees, exact for
normal samples, as mismatch is to first order: the upper is 1.28, 1.20 and 1.13
times the estimate at 30, 50 and 100 samples. A mean's are plus or minus
Student's t s / sqrt(n); |mean| below its limit at 95 % is |x̄| + t s / sqrt(n)
below it. So a block passes only where its samples show the limit met at 95 %, a
test of its own at each condition: a block that meets a limit by a hair fails
until it has the samples or the margin. The level is Ledare's,
`spec.CONFIDENCE`, the same in every spec, so that margins compare across blocks
and a spec can't buy a pass with less confidence. The report keeps the bound as
the measurement's `value`, so that its margin is still the limit less the value,
and the estimate, n and the confidence in `Measurement.sampled`, which the
datasheet, the runner's messages and a sweep's legend show. A yield, a fraction
of samples that pass, would take the Clopper-Pearson bound: with none failing,
95 % confidence of a 99.73 % yield, within 3 sigma, needs 1108 samples, which is
why the specs bound sigma. *Rejected:* more samples everywhere (each check pays
for a margin that most don't need, and a point estimate still passes by luck at
the edge); a fixed multiplier of the estimate or of the limit (it ignores n, the
same allowance for 30 samples as for 400); a level per check or per spec, or in
the requirements (a check could lower it to pass, and no use states one); the
estimate as `value`, with the margin from the bound (the margin would no longer
be the limit less the value, and every reader that shows the value would show a
passing number beside a failure); a tolerance interval on the offset, |mean| + k
sigma (it mixes the two limits that the requirements state apart); bootstrap
bounds (they need many samples to be right in a tail, and the chi-square's are
exact for normal samples); an allowance in the lenient direction, passing unless
the samples show a failure (the problem: a thin margin passes by luck).

**The quantiles that bound a statistic are scipy's, a table of each number of
degrees of freedom up to 9,999, which a build action computes and the
expectation core compiles in, so that a statistic takes at most 10,000
samples.** The chi-square's and Student's t's quantiles have no closed form, and
the reports hold scipy's doubles of them: `chdtri`, cephes' inverse of the
incomplete gamma function, and `stdtrit`, cdflib's search over the incomplete
beta. The core is Rust, which the runner of specs as data shares, so it calls no
scipy; a table that scipy writes, `quantiles_binpb` of ledare/spec/BUILD.bazel
(quantile_table.py), is scipy's doubles by construction, on whatever platform
builds it, at the core's confidence, which the crate's test checks the table of;
statistics_scipy_test holds each quantile, and `sigma` and `mean` of random
samples of every number that a spec or a test takes, to scipy's and numpy's. The
specs take 2 to 176 samples and the tests took up to 4,000
(ledare/sim/mismatch_test.py, which step 8 of proposals/done/measurement_api.md
ported to ledare/toolbox/ngspice/compile/mismatch_tests.rs); the table, 240 kB
in every program that links the core, bounds up to 10,000, and a statistic of
more is refused, naming the bound. *Rejected:* cephes' and cdflib's routines
ported (scipy's doubles would rest on their every call of libm and on whether
their compiler fused a multiply and an add, as clang may on arm64, which no port
repeats; and each platform's wheel gives its own, which a port would fix to
one); scipy called by the reports' program, as it was (no program of the Rust
runner could, and scipy was in every report action's sandbox); a table in the
source tree (it would be rewritten by hand at each upgrade of scipy, where the
action follows the lock file's); more degrees (each 10,000 add 240 kB to every
program that links the core, for samples that no check takes).

**A statistic is of quantities, of their values in one unit, their normative
unit (`normative`), and is in that unit, a spread in its differences', which the
estimate keeps as it scales, shifts and takes an absolute value where that has a
meaning, and composes as a quantity's as it multiplies, divides and converts; no
arithmetic statistic is of values in dB, levels or compound units with a
logarithmic part.** `sigma`, `mean` and the gradient sensitivities refuse a
sample that is a number, whose unit nothing states, and, by the decibels and
ratios proposal's step 4, one in dB, a level or a compound unit with a
logarithmic part (`bounds::statistic_unit`, which the checker, the runner and
the core call): `mean` and `sigma` are the arithmetic mean and the standard
deviation, of which a value that composes by ratio takes neither, and a
sensitivity of one would be in a compound unit with a logarithmic part, which no
arithmetic makes. Each refusal says what to write: `mean(to(x, "W"))` of levels
in dBm, the statistic of `amplitude_ratio(x)` or `power_ratio(x)` of values in
dB, and `geometric_mean(x)` and `geometric_sigma(x)`, the mean and the spread of
their figures in dB, which the proposal's step 7 added ("A geometric statistic
is the mean or the standard deviation of its samples' logarithms, ..."). Where
an expectation takes a statistic, the core refuses one in dB, a level or a
compound unit with a logarithmic part (`Expectation::new`), so that one made by
hand, as Python's `Estimate` may be, a difference in dBm, reads as no level
against a reference, while a statistic in `W` is held to a limit in `dBm` as any
value in `W` is; but a geometric one in dB or a level (`Statistic.geometric`),
which no compound unit is either. Samples of one figure may come in several
units, as a bench's choice (proposals/done/units.md, "Expectations"). So `sigma`
and `mean` convert each sample into one unit, `V` of samples in `mV`, and give
their `Estimate` its unit (`Estimate.unit`): a mean's is the samples', a
spread's the unit of their differences (`difference_unit`). The normative unit
is the one that the samples establish, whatever their order, V of 1 V and 500 mV
either way; samples that disagree, V and A, establish none, and a statistic of
them is refused. A spread of temperatures in degC is in K, and the checker types
`sigma` so, in the unit of its samples' differences, and every statistic in the
unit that the core reads its samples in, their normative unit, `1` of gains in
`V/V` (`arithmetic::samples_unit`, `of_samples`), so that `to(sigma(t), "mK")`
checks and `to(sigma(t), "degC")` is refused before the run, as the run refuses
it. What arithmetic means depends on the estimate's unit's kind
(`quantity.kind`), never on a spelling: an absolute temperature (`degC`) or
linear, a spread in V or K among the last; an estimate in dB, a level or a
compound unit with a logarithmic part, which no statistic makes, takes none. An
estimate keeps its unit as it scales by a number and takes an absolute value, as
the specs' `3 * sigma(...)` and `abs(mean(...))` do, but an absolute temperature
takes neither: 2 times a mean of 25 degC isn't 50 degC. It shifts by a
difference of its unit, in the unit of its differences (K of degC), keeping its
unit; an absolute temperature less a value of its unit is a difference,
`mean(temperatures) - target` in K; a difference shifts by a difference alone,
so a temperature plus a temperature raises. Multiplied or divided by a linear
quantity, as by a target, it is in the product or the quotient of their units,
and over one of its own dimension their ratio, in `1`, as a quantity's
arithmetic gives ("An expression of a Monte Carlo statistic is the estimate's
arithmetic, ..."): an absolute temperature takes neither, nor anything a value
in dB, a level, a temperature in degC or a compound unit with a logarithmic
part, as no estimate by 10 dBm or 20 dB. `to()` converts it as a quantity
converts, so that a spread, a difference, converts within its differences'
dimension, and one in K into degC is refused, as degC alone is an absolute
temperature; into dB, a level or a compound unit with a logarithmic part it is
refused, as its arithmetic is linear. The core converts a statistic's estimate
and the bounds that its limit checks, the lower for `at_least`, the upper for
`at_most` and both for a range, as a level and a linear value of its dimension
meet in a comparison: the mean of 1 and 100 mW is at most 363 mW at 95 %, so at
most 25.6 dBm. A linear statistic held to a limit in a level is judged in the
level's linear unit, the limit converted into it, by the decibels and ratios
proposal's step 8: which bound a range checks, whether it passes, and which of
`worst(...)`'s members is recorded, so that the limit's spelling, `1 mW` or
`0 dBm`, changes none of them (`Judged`, recording.rs). The measurement shows
its figures in the level, a bound below zero, which has no level, at -inf, under
every level (`Value::shown`): of the mean of 1 and 2 mW, whose lower bound is
about -1.66 mW, `at_least` of `0 dBm` fails as of `1 mW`, where it was refused
before step 8, and of a range from 1 to 100 mW, or from 0 to 20 dBm, a member of
3 mW is nearer failing than one from 11.46 to 93.54 mW, where a ranking in dB
chose the other. *Rejected:* the statistic in the first sample's unit (two specs
of one figure would differ by a bench's choice); a statistic of values in dB or
of levels, of their linear values by default or of their levels where the spec
named `unit="dB"`, as before step 4 (the mean of levels isn't the level of the
mean, their spread is a ratio's, which a spread in dB that adds and scales
computes wrong, and a spec's statistic would compute one thing where a file
wrote the field in `V/V` and another in `dB`); a guard in the core on a spread
of levels held to another unit, which step 4 removed with the spread that it
guarded; every bound converted (a valid one-sided check would raise for the
bound that it doesn't check); an estimate over a quantity of no unit, which the
spec stated by hand, as proposals/done/units.md ("Computed limits are made by
hand") left a statistic's quotient until the decibels and ratios proposal's step
8 carried its units; a linear statistic judged in its limit's level (a bound
below zero had no level, and refused what the same limit in `mW` failed, and a
margin in dB ranked `worst(...)`'s members otherwise than one in `mW`); a
negative bound refused against a level (the limit's spelling decided whether a
finite statistic was judged).

**A geometric statistic is the mean or the standard deviation of its samples'
logarithms, `geometric_mean` in its samples' unit and `geometric_sigma` a
factor, never in its samples' unit, bounded as `mean` and `sigma` are of the
logarithms; it is an estimate of a kind of its own, whose arithmetic is a list
of its own, a geometric sigma's power by a positive number, which the checker
and the core hold alike.** By the decibels and ratios proposal's step 7, the
ratio column's statistics, beside `mean` and `sigma`, which refuse samples in dB
and levels ("A statistic is of quantities, ..."). Of linear samples they are of
the natural logarithms of their values in their normative unit, each figure the
logarithm's exponential: `geometric_mean` of 1 V and 4 V is 2 V, the same of the
samples in mV, and `geometric_sigma` a number of at least 1, in `1`. Of samples
in dB or levels, which are logarithms, they are of their values in the first's
unit, as two levels against different references compose in the first's, the
same quantities either way, the mean in that unit and the factor in dB
(statistics.rs, `geometric_mean`, `geometric_sigma`). Their bounds are `mean`'s
and `sigma`'s of the logarithms, Student's t's and the chi-square's, exact where
the logarithms are normally distributed, the assumption that `sigma` states, on
the logarithmic scale; statistics_scipy_test holds them to numpy's logarithms
and scipy's quantiles computed apart, to the bit of samples in dB and levels,
and to 1e-12 of a logarithm of linear samples, as numpy's logarithm may round
otherwise than the platform's. A linear sample is positive and finite, and a
sample in dB or a level finite, so that −∞, the level of none, is refused; all
are of one kind and one dimension; and none is a temperature in degC, whose
ratio depends on where its zero is, nor of a compound unit with a logarithmic
part: the checker, the runner and the core refuse a sample's kind alike
(`bounds::statistic_unit`), and the core what only the run has, each naming the
first such sample by its position,
`geometric_mean(...)'s sample 0 is -0.002 A, which isn't positive`, where
`geometric_mean(abs(...))` is the magnitudes'. A statistic marks that it is
geometric (`Statistic.geometric`, of a spread `spread` too), as does its record
(`Sampled.geometric`), which a merge keeps, and which the report's words and the
verification view's say, "the 95% bound of 30 samples' geometric estimate 1.02",
as a factor of 1.02 or 0.3 dB would read as an arithmetic spread's. Whether its
samples spread is decided once, of their logarithms, when the core computes it
(`Statistic.unspread`; "A statistic of samples that don't spread is refused"). A
geometric sigma of linear samples keeps its figures' natural logarithms
(`Statistic.log_estimate`, `log_lower`, `log_upper`), which its power multiplies
before they are exponentiated, so that a factor past the doubles' range to a
small power is one within it: of 1e-300 V and 1e300 V, whose upper factor is
past the doubles' range, the power 0.01 is about 4.55e67. Where an expectation
takes a geometric spread, the core holds it to a factor's domain, a number of at
least 1 or a value in dB of at least 0 dB (`factor_domain`), as one made by hand
of figures under 1 would pass any limit that a factor passes. Its arithmetic is
its own list, in the one definition that the checker and the core call
(`bounds::arithmetic`, `Operand::GeometricMean` and `GeometricSpread`, of a
derived value that names one too; "A statistic's arithmetic is defined once,
..."), which a later step that widens `mean`'s and `sigma`'s arithmetic keeps,
and the core computes its power's figures (`Estimate::raised`): a geometric
sigma to a positive number's power, its bounds raised alike, a factor in `1` to
the power and one in dB times the number, `geometric_sigma(x) ** 3` three sigma.
Everything else is refused, each in words that end with the list
(`bounds::geometric_refusal`, `GEOMETRIC_TAKES`): `3 * geometric_sigma(x)`,
whose words name the power; a product or a quotient with a value in dB, as a
spread of 2 dB over `q("3 dB")` would be one of −1 dB, under any limit; an
exponent that isn't positive and finite, as a negative one would make every
spread a factor under 1 and 0 would leave none, which the checker refuses where
it is written in place and the core where only the run has it; any arithmetic,
`abs`, function or `to()` of `geometric_mean`, which a limit of its kind holds
in the limit's unit as any value; and two statistics combined. The checker types
no statistic as a quantity, so that `3 * geometric_sigma(x)` of samples in dB is
refused naming the power rather than as a number's scale of a value in dB. A
geometric spread holds no guideline (`holds`), which sign-off reads of a
standard deviation's bound, until a block needs one, and the checker and the
core refuse one that names one; and a factor records no relative margin ("A
margin is the signed distance from the value to the bound that applies, ...").
Python's statistics compute neither, as no Python spec or test takes one and
Ledare adds no production Python: spec.py's `Estimate` has no `geometric`, and
the extension gives `geometric_mean` and `geometric_sigma` to
statistics_scipy_test alone. *Rejected:* `3 * geometric_sigma(x)` as three sigma
(a number scales a factor's figure by difference, which the ratio column repeats
by its power; both reading tests' agents read `** 3` right once read, and the
refusal names it); `geometric_sigma(x, sigmas = 3)` (the proposal's alternative,
kept for writers who stumble); `mean` and `sigma` of samples in dB as their
geometric statistics, told by where a conversion is written (one name of two
meanings); the statistics of levels in their normative unit, as `mean`'s are
(that of `dBm` is `W`, whose mean is the mean power, `mean(to(x, "W"))`); a
factor in its samples' unit (a spread by ratio is of no unit; a factor of 1.05
in V would read as 1.05 V); a factor of samples in dB in `1` (its dB is the
factor's own spelling of samples written as logarithms); the arithmetic
estimates' list widened to a power (a power of a spread by difference means
nothing).

**A statistic of samples that don't spread is refused.** The core raises for a
statistic of Monte Carlo samples whose bounds coincide, to 1e-12 of their size
or the limit's, and the report keeps why as the test's error, with the
measurements that the test made before it. Such samples measure no mismatch, and
a check of them passes measuring nothing: the CDAC's 3-sigma DNL and INL on
gf180mcuD were 0 and passed while GF180's models gave its MIM capacitors no
mismatch (ledare/toolbox/ngspice/docs/decisions.md, "A cell whose models draw no
mismatch gets one from the PDK's documented matching"), and so did the current
DAC's 3-sigma INL at codes 0 and 7, which its endpoint line passes through, on
both PDKs. The tolerance is far from both sides: rounding leaves about 1e-16 of
the values or the limit, and of the blocks' checks, the bound nearest its
estimate stood 0.66 % of its limit from it. A block leaves such a statistic out,
as the current DAC's linearity does its endpoints, or gives the devices that it
depends on a mismatch. Of several statistics that an expectation holds to its
limit (`worst`), the core refuses only the one that it records, which the check
rests on: the CDAC holds every code's spread to its budget, those of its end
codes 0 by the line through them, and its check measures the others. The samples
spread or don't in their own unit: the core checks the statistic as its samples
gave it, before it is converted into its limit's unit, against the limit's ends
converted into the samples', so that powers that don't spread, whose bounds of 0
W would be -inf dBm, are refused held to `-60 dBm` as to `1 nW`; where the ends
don't convert, the statistic in the limit's unit. A geometric statistic's
samples spread or don't as the core decides once, of their logarithms, when it
computes the statistic, before any conversion or power, a decision that the
statistic carries and nothing derives again (`Statistic.unspread`,
statistics.rs): the standard deviation of their logarithms about their mean is
within 1e-12 nepers, of linear samples their natural logarithms in their
normative unit, of levels those of their magnitudes from their figures in dB,
each in its own unit, the logarithm of its reference in its linear unit plus its
figure at that unit's power degree (`level_nepers`), and of values in dB their
values at `LN_10 / 20` nepers a dB, each set summed in its sorted order. So the
test is the same of a factor near 1, of values near 0 dB, of levels in `dBm` and
`dBW` in either order, whose order chooses the unit of their mean, and of the
statistic to any power. No number is a pass: where the deviation, or the
statistic's estimate or bounds in its logarithms, aren't finite numbers, as of
samples past the doubles' range, the core refuses the statistic, rather than a
comparison with no number reading as samples that spread. *Rejected:* levels'
logarithms of their values converted into their linear unit (equal levels of
-4000 dBm underflow to 0 W, whose logarithms are -inf and whose deviation is no
number, which read as samples that spread and passed a ceiling of 0.3 dB); a
geometric statistic held to its bounds' and its limit's sizes, as `sigma`'s is
(a factor's bounds stand about 1 whatever its spread, and one power's mean in
dBm and in dBW, -100 and -130, would be held to tolerances of different sizes);
its bounds' logarithms' width, derived again where it is recorded (bounds
already exponentiated and raised move it: values in dB a rounding apart passed a
0.3 dB ceiling to the power 100, a real spread of 1, 1.02 and 1.04 V was refused
to the power 1e-12, and which of two references came first moved a mean of
levels across the cutoff); a failed measurement with a reason (its margin, which
sweeps and optimizers read, would be made up, as the bound is the estimate and
passes, and `Measurement` would need a field that only this sets); refusing in
`sigma` and `mean`, which also reduce statistics that no check rests on (the
CDAC's spread at its end codes, and the drops' unit sigma in
`signoff/measure/symmetry_readings.rs`); refusing every statistic of `worst`
that doesn't spread (the CDAC's end codes would refuse a check that its other
codes measure); a tolerance of the values' size alone, which misses rounding
about a value that is 0 by construction; a warning, which passes.

**A test holds a statistic of Monte Carlo samples to what it expects within the
interval that their number gives, at 99.9 %.** Samples are reproducible, so a
test's statistic is the same in every run, but a change that redeals them, a
dealing of Ledare's or a device renamed, moves it by its sampling error, and a
tolerance chosen by hand doesn't say whether it allows that:
`operating_point_test` held the current mirror's unit sigma, of 100 samples, to
5.2 ± 0.2 mV, 4 %, where 100 samples know a sigma to about 7 %, and commit
22a235d3c's dealing moved it to 5.64 mV. So a test checks a mean or a standard
deviation with `assert_mean` and `assert_sigma` (`spec/sampling_error.py`),
which fail unless what it expects lies within the statistic's two-sided interval
at 99.9 %: Student's t's for a mean, the chi-square's for a standard deviation
against the population's, and the F distribution's against another estimate of
it, from independent samples, as the 5.2 mV of 100 of ngspice's draws that
proposals/done/matching.md measured, or the PDK's models' own spreads in the
conformance test. A redeal then fails a check one time in a thousand, on average
where the other estimate is a figure that doesn't redeal, as the probe's. A test
takes the samples that its interval needs to exclude the mistake that it guards
against, where samples of its own can, and says what its interval excludes: the
conformance test's parallel devices take 64, as its mistake, each varying as one
of them, doubles their spread, and the interval of 24 reached 2.06; the units'
sigma, against the probe's 100 samples, may pass a factor of the square root of
2, which more samples of its own would hardly change. A bound on an effect that
has no expected value, as the residual between a device and its fingers written
apart, says at what confidence its samples hold it; a range that states only an
order of magnitude, a unit sigma of millivolts, is neither. *Rejected:* pinning
the statistic that the reproducible samples give, as commit 22a235d3c did (every
redeal fails it, and it checks what these samples give, not that they spread as
the population does); a tolerance chosen by hand (too tight or too loose for n,
and silent about which: the parallel devices' 0.6 to 1.6, of 24 samples, held at
97.7 % and passed their doubling one time in seven); the spec's bounds at 95 %
(two-sided, an interval at 90 %, which a redeal leaves one time in ten); a level
per test (a test could widen its interval until it passes).

**A spec's `monte_carlo(...)` varies every device that varies, and only a look's
says which, with `only` or `without` (proposals/done/mismatch_budget.md, "Why a
look").** A spec states what the block's use requires of the real part, every
device of which varies, so the spec's reader refuses both keywords in words that
point to a look (`names::masked_in_a_spec`), and its structure refuses a model's
mask alike. A look's query that simulates plans masked samples in a pool of its
own ("A look's population says which devices draw mismatch, ...", in the looks'
entries). The statistics above, their bounds and the refusal of samples that
don't spread are unchanged: a look judges nothing, so a group that adds no
spread is a result, not a refusal. *Rejected:* the keywords on a spec's
population (a test that reads several fields of one measure, as a comparator's
offset beside its raw offset and its loop gain, loses the spread of what a mask
leaves matched; qualification refuses a group that adds no spread; every group
repeats the check's simulations in `bazel test //...` and in each sweep's
variant; and a group under study would edit the block's verification target);
budgets enforced by a spec (deferred until a project's coupled children need
one).

## Hooks, DC states and activities

**The hooks that a check reads are declared, never found by overriding a method
or by a name, and a spec that answers neither way is an error; a block opts out
of a check by naming the check, with a reason, in its exceptions file.** A spec
answers two questions about its circuit: whether its block has DC states,
`@operating_point()` on each method that builds one,
`(self, condition: Condition) -> Block`, exactly one of them `typical=True`, or
`no_operating_point="why"` in its class statement; and whether it switches,
`@activity` on each method that builds a period of its activity,
`(self, condition: Condition) -> Activity`, or `no_activity="why"`. The
framework finds the methods by their decorator (`dc_states`, `typical_state`,
`activities`), and `Spec.__init_subclass__` fails, saying what to add, for a
question answered neither way or both, not exactly one typical state, a hook on
a base of the spec, or an empty reason; a misspelt decorator or keyword fails at
import, and ty checks a hook's signature and the keywords. A refusal is a fact
of the circuit, not an excusal: a check that reads the hook fails unless its
target opts out of the check (`unchecked`: the symmetry test's `drops` where it
refuses DC states and a group asks for the drops, the electromigration test's
where it refuses both, which every check that reads its simulations follows).
Both refusals stay, so that a block that is biased and also switches hard, as a
charge pump is, can't skip the activity question. A block with a differential
pair at its inputs also says which hooks hold each input above the other, or why
its use holds neither (below, "A block with a differential pair at its inputs
declares its steered states, ..."). *Rejected:* `Spec.operating_point`, a method
of the base class that returned None unless a spec overrode it (a misnamed
override defined a method that nothing called, and the drops went unchecked);
keeping it with a check that some spec overrides it (a misnamed override is
still a new method); a default refusal (the omission that the rule is for);
refusals in `ledare_block` (they describe the circuit; opting out of a check is
the use's); the refusal as a class decorator (Python calls `__init_subclass__`
before it applies one, so seeing it needs frame inspection); a lone state
typical without its mark, or states read from a helper base (a default that
decides where the drops are taken, or a hook that no line of the spec declares);
inferring that a block switches from its `CLOCK` ports (a charge pump's `UP` and
`DN`, and an inverter's input, are signal ports).

**A spec's typical DC state is where the symmetry test takes the drops.** Each
state's testbench places the block under test once, at inputs that its tests use
(a current mirror's 10 µA in); the current DAC declares full scale both ways
beside midcode, its typical state, for electromigration, whose test simulates
every state at the use's temperature, at each of its supplies and every MOSFET
corner with every passive corner, and takes, wire by wire, the worst
(signoff.md). The symmetry test and a sweep's `sym` simulate the typical state
at the nominal condition with the schematic under test, and the children test
checks the blocks that every state's testbench places. Each device's current is
that of a copy of it in a testbench of its own, its terminals held at the
operating point's voltages, as ngspice gives currents only of voltage sources
and both PDKs write their MOSFETs as subcircuits. A block whose groups ask for
the drops fails its symmetry test unless its target's `unchecked` names `drops`,
where its spec refuses (a clocked comparator), or its `known_violations` lists
the group under `drops`, where its typical state leaves the members off (below 1
nA a finger); the report says why they aren't checked, and what the spec
declares, its typical state or its refusal, by which the test holds the opt-out
(signoff.md, "The symmetry test reads `symmetry` and `drops`, ..."): the
readings record what the spec declares, from its hooks (`declared_part` in
ledare/signoff/measure/symmetry_plan.rs, which the readings' program
signoff/symmetry:read calls), and the crate `signoff_symmetry`'s
`drops_unchecked` chooses the reason from what they record, as
`operating_point.unchecked_drops` chose it from the spec's class, a test holding
the reasons in their words (symmetry_readings_tests.rs), and the check's program
reads it of the readings. *Rejected:* a default reason (a caller that forgets it
reports a wrong one); a device's current read inside its subcircuit (each PDK
names it its own way, and applies a multiplier there); ammeters in series with
the block's devices (ideal elements in a manufacturable module); a bench named
beside the spec in `ledare_block` (it is the spec's); the drops at every
condition or state (they are held against the random spread at one bias);
passing a block that refuses, its drops reported as unchecked (the excusal is
the target's `unchecked`, which says why); failing it with no way out (a clocked
comparator has no DC operating point).

**A spec's activities are what its use sustains at most, each a testbench, the
transient that simulates it and the period that it ends with, which the
electromigration test measures.** An `@activity` method returns an `Activity`: a
testbench that places the block once, driven as its use drives it without pause,
as a bench of the spec's tests drives it, the transient that simulates it, and
its period, which is the transient's last; the spec states how many periods come
before it, from the initial operating point, by the transient's stop time,
enough for the last to be periodic. A spec declares the activities that carry
the most current that its use sustains, each wire's, which may take several: a
run of one decision of either sign, as each discharges one side, at either end
of an input range where the end that draws more differs by PDK, as the
comparators' READMEs measure them ("Electromigration"). How often a use drives
its block is a requirement, as the comparators' `clock_period` and the logic
blocks' `rate` are. The electromigration and voltage tests simulate every
activity at its use's conditions, and the children test checks the blocks that
every activity's testbench places. *Rejected:* a period that the framework
chooses, its stop or the number of periods before it (a parameter that the
spec's bench knows, chosen quietly); the check's own testbench for a block that
switches (the spec's bench drives it as its use does); one activity of
alternating decisions (each side's nodes discharge every other period, half of
what a run of one decision puts through them).

**A logic block's activity drives its input from gates, copies of the gate that
the input drives, in place of the driver that no use states; the tests' benches
keep their ideal edges.** An ideal source holds its node at the rails, where a
gate's output is kicked past them through the overlap of its own transistors'
gates, and the gate that it drives kicks it back; and its edge is one that the
bench picks. A use drives a logic input from a gate, but none states which. So
the inverter's and the buffer's activities place a chain of `COPIES` copies of
the inverter that their input drives (`driver(dut())` and
`driver(dut(), child = part("X1"))`, "A logic block's driver is an element of
its fixture, ...": the inverter itself, the buffer's first stage), the first
taking the bench's 20 ps edges and the last driving the input, so that the block
sees the edge of a gate that gates drive (proposals/done/signoff.md, step 7). A
copy is a fanout of one, the sharpest edge that a gate like the input's gives;
the chain is the block's own code, or its child's, so that it adds no
dependency. Four copies, the fewest after which one more moves what the block
sees by less than the transient's tolerance, and an even number, so that the
input rises when the source does: the inverter's README measures one to six
("Electromigration"), every length with as many items over their figures. The
tests keep their ideal edges, as their limits are stated from them ("the delay
from a 20 ps input edge"), and the comparators' clocks keep theirs, 2 % of a
period: no use states what drives them, their use's SAR logic is no block, and
the buffer, the one block here that cycles at their clock's rate, would make
each comparator's parameters hold a buffer's, as a child that only its
activities' testbenches place, and every one of its actions depend on the
buffer's code. *Rejected:* a rise time for the ideal source (a figure that the
bench picks by hand, and an ideal ramp holds its node at the rails still); fewer
copies (the result moves with their number, two the furthest); the use's own
driver, which only inverter_x3's use names, the buffer's first stage, and which
its spec, the inverter's, can't place (a variant names no children of its own);
the tests' benches driven alike (their limits and the qualification tables would
move with a stimulus that their requirements don't state); the comparators'
clocks driven by the buffer, as a child (above).

**A block with a differential pair at its inputs declares its steered states,
the hooks that hold each input above the other, or says why its use holds
neither; the electromigration test checks it against the schematic's pairs.** A
differential block's balanced state puts half its tail through each side, but
wear follows the most current that each wire sustains, and held apart the whole
tail runs through one side: the resistor-load preamplifier's landings carried
1.40 of their limit there and 0.73 balanced (proposals/done/electromigration.md,
step 7). So a spec marks the hooks that hold an input above its mirror image,
with the input: `@operating_point(steered="inp")` on a DC state, which holds one
and isn't the typical state, and `@activity(steered="inn")` or
`@activity(steered=("inp", "inn"))` on an activity, which may hold each in turn;
or it says why its use holds neither, `no_steering="why"` in its class
statement, as `no_activity` says why a block doesn't switch. The pair is the
schematic's: two input ports on the gates of a source-coupled pair (two MOSFETs
of one polarity sharing one non-rail, non-gate source/drain net, with distinct
drains), paired either as mirror images of each other (`symmetry.partial` from
`symmetric` or `mirrored`, in the block or in a block on its axis) or by an
explicit `differential_pair` intent (directly in the block, or lifted from a
placed child whose explicit differential pair connects directly to two distinct
ports of the parent, never through intermediate nets or switches). Explicit and
symmetry-inferred pairs merge by input pair and deduplicate devices so declaring
`differential_pair` alongside `symmetric` never double-counts currents, while
multiple device pairs on the same two inputs (such as complementary NMOS and
PMOS pairs) combine into one pair. Pairing one input with more than one distinct
counterpart is refused as a symmetry error (`Class::SymmetryError`), keeping
every input's counterpart unambiguous. The electromigration test, before it
measures, as it checks the opt-out, fails where a pair's input is held high by
no marked hook and the spec doesn't refuse, where a mark names no pair's input,
and where the spec refuses but the schematic has no pair; a target that opts out
is exempt. What holds the inputs apart, and how far, is the spec's, from its
requirements or the most that its input range allows, never the framework's: a
DC state where the use holds them apart for a period or more, an activity where
the block switches, and where it is steered only while it slews in a loop, an
activity of its use's slewing, not a state held apart, as a loop that its input
range keeps from saturating never holds its inputs apart, the limits hold a
current by its average over a period, and its RMS on sky130A, which slewing both
ways keeps near each side's balanced current, and at DC no current flows into
the load. The blocks' READMEs give what each declares and what it measures
("Electromigration"). The report says how the pair splits its current at each
steered DC state, held to no threshold (signoff.md). *Rejected:* the refusal in
the target's exceptions file, as the opt-out is (it answers for the spec's
hooks, which a variant shares with its block, and a variant whose use holds its
inputs apart needs hooks that hold them, a spec of its own, or a requirement
that states the rate at which its spec's activity slews it); the pair from the
input ports alone, which would count mirrored clocks, biases and capacitor
plates (a DAC comparator's array inputs), by their names (hooks are never found
by a name), or from matched groups (a ratioed group isn't a pair); the framework
holding the typical state's inputs apart itself (it would choose the input
quietly, and a follower's loop can't be held apart); detecting steering from a
testbench's sources' values (an inference); one direction only (each side's
wires have their own worst); a marker decorator stacked on a hook (two
decorators whose order matters); a threshold on the pair's split (a framework
constant); a state held apart for an amplifier in a loop (above).

## Gradients

**Gradients across a block are conditions of its spec, which measures what
changes per unit of gradient.** Common centroids, interdigitation and
cross-coupled quads cancel gradients across the die, of threshold voltage and of
current factor, which no model had, so the low-offset OTA's spec and Monte Carlo
passed a plain pair as well as its quads (finding 10 of `blocks/ota/README.md`),
and a search would drop the quads, which cost wiring. Neither PDK publishes a
gradient, but a small one moves a measurement in proportion to it, so a figure
per unit of gradient compares layouts whatever its real size
(proposals/done/gradient.md). A `Condition` may carry a `Gradient`
(ledare/sim/gradient.py): a parameter, threshold or current factor; a polarity;
a direction; and a size, in V/m or a fraction per metre, about the centre of the
block's cell. A measure in `gradients(...)` prepares sixteen measurements: each
parameter and polarity along x and y at ±10 µV/µm or ±1 %/mm, in their order.
The expectation core reduces their parts odd in the gradient, per V/m for the
threshold (a measurement in volts gives a length, 1 µm being 1 µV per mV/mm) and
per %/mm for the current factor, with each parameter's `worst`: the sum of the
two polarities' lengths of (x, y), the most that two gradients of size one, one
per polarity, each in its own direction, move it by. The expectation core
computes both, from the cases in gradient_cases.bzl's order, each length with
`//third_party/cpython:portable_hypot` (CPython 3.12's `math.hypot` algorithm
kept for cross-platform bit-exactness, re-exported in ledare/spec/gradients.rs;
"The expectation core is the crate `expectations`, ..."), and holds the
reference gradients' sizes, which the conditions read. A spec bounds the worst
with a limit, from its budget and the gradients that it assumes, and the figures
are in its report, its datasheet and a sweep's table like any other measurement,
after layout: the check before layout, which reads none of the layout, leaves a
gradient test to the check after layout ("A spec check before layout reads none
of the block's layout, ..."). Of the low-offset OTA at its sizes, the base OTA's
plain pair gives 23.4 µm (gf180mcuD) and 139.1 µm (sky130A) after layout, the
quads 0.025 and 0.056 µm; per %/mm, 27.6 and 82.5 µV against 0.11 and 0.04 µV,
as the proposal's spike measured them. ledare/spec/gradients_tests.rs holds the
reduction on made-up measurements: the cases in gradient_cases.bzl's order; the
parts odd in each gradient, per unit of it, a common shift left out, in IEEE's
order and their unit; and polarities whose parts cancel under one gradient,
which `worst` adds. hypot_cpython_test holds the lengths to CPython's
`math.hypot`, to the bit, on random vectors; the runner's tests.rs the sixteen
conditions of `gradients(...)`, and report_tests.rs a report's worst to the
reduction of its cases. *Rejected:* a gradient of threshold alone (it counts an
OTA load's difference by its transconductance over the pair's, 0.12 on
gf180mcuD, where a gradient of current factor counts it as the pair's; and
stress from the package acts mostly on the current factor); one gradient for
NMOS and PMOS (the pair's part and the load's cancel by the sign convention's
accident: SKY130's plain pair gives 139.1 µm per polarity and 28.9 µm with one
gradient, and the polarities' dopings, wells and responses to stress differ);
gradients as random variables in Monte Carlo (it mixes an assumed distribution
of gradients into the random offset, and needs many samples for what sixteen
simulations show); a gradient size per PDK in its descriptor (the PDKs publish
none, and the figure per unit of gradient needs none: the size that a spec
assumes is the design's, which `blocks/process.py` states for every spec since
proposals/done/gradient.md's step 5, below); gradients before layout too, on the
schematic at the places of the drawn cell's fingers, as the spec checks measured
them until the owner's decision of 2026-12-05 (the drawn cell gives the
low-offset OTA's plain pair the extracted netlist's figures within 0.1 %, and
its quads, a thousand times smaller, figures 2 to 10 % below the extracted
netlist's, which adds the wiring's mismatch, so both rank the pictures alike;
but the check before layout then waited for every draw, and failed where the
layout didn't draw: a test that wants the figures before layout reads the cells
in a check of its own, as the low-offset OTA's quads' and plain pair's do); a
gradient over matched groups only (a real gradient shifts every device; the
OTA's tail and bias add at most 0.0005 µm on the axis, but a block's other
devices needn't be so small a part); measuring at one sign of the gradient (the
part even in it is a fifth of what the quads leave at 10 µV/µm); a larger
reference gradient (at 100 µV/µm SKY130's one-row common centroid's figure along
a 170 µm row reaches the third order, 0.052 rather than 0.021 µm).

**A finger's threshold is shifted by a source at its gate, and its current
factor by its instance multiplier.** Under a threshold gradient, the netlist
gives each finger of its polarity a voltage source in series with its gate, of
the finger's shift s: an NMOS finger's gate voltage lowered by s, a PMOS
finger's raised, which acts on its current as a rise of |Vth| by s does, in a
transient as at DC. Under a current-factor gradient, it scales the finger's
instance multiplier `m` by 1 - b: at the same terminal voltages its current
falls by b, with its transconductance and output conductance, and so do its
charges, as they would with its width or its gate oxide's capacitance, though
not with a gradient of mobility, which stress gives and which leaves the charges
as they are; but it adds no path between the finger's terminals, which the
current-controlled source did (below). A positive shift weakens a finger of
either polarity. Neither names anything inside a PDK's subcircuits: GF180MCU's
pass `m` to their BSIM4 instance, and ngspice multiplies SKY130's, whose
subcircuits don't declare it, by the instance's; and neither changes the
parameter that counts parallel devices for the mismatch (`par`, `mult`), so a
finger keeps the mismatch that it draws in a Monte Carlo sample. That keeps a
sample's mismatch as it was in an extracted netlist, whose fingers are devices
already, and in a schematic whose MOSFETs have a finger each. A schematic's
MOSFET of several fingers or a multiplier, which a gradient has written a finger
at a time (see "A block under test carries the places of its fingers" below),
takes each finger's own values, whose sum is the whole device's, so it moves
alike to first order (ledare/toolbox/ngspice/docs/decisions.md, "Mismatch is
dealt by device, ..."). Each PDK's conformance test checks, at two fingers 100
µm apart, that one current at one drain voltage needs gate voltages 1 mV apart
at 10 mV/mm (the NMOS's further along higher, the PMOS's lower) and that the
other polarity's gradient moves neither; that at the same terminal voltages
their currents differ by 0.05 % either way at 1 %/mm; and that sources of 0 V
leave a Monte Carlo sample's currents of one-finger devices within 1e-9, and 1
%/mm scales them as it scales the nominal ones. *Rejected:* a current-controlled
source across the channel, which takes b of the current that a source of 0 V in
series with the drain senses, as proposals/done/gradient.md proposed (at DC it
gives the multiplier's figures, the OTA's within 0.0001 µV per %/mm, but in a
transient the drain's current includes its charging current, of which it takes b
too, from the drain to the source: the StrongARM's and the double tail's figures
per %/mm on gf180mcuD, before layout, were 7.4 and 5.3 µV for their NMOS sensed
at the drain, 23.9 and 27.8 µV at the source, and 6.9 and 3.7 µV with the
multiplier); `delvto` on the instance line (both PDKs wrap their models in
subcircuits, which take only the parameters that they declare, and ignore it
without a warning); `alter` of each BSIM4 instance's `delvto` (it is the models'
own threshold shift and works, but on GF180MCU it replaces the mismatch that the
subcircuit draws as the same parameter, so that gradients and Monte Carlo can't
be combined, and it names the instance inside each PDK's subcircuit; on the
OTA's figures it differs from the gate source by 0.8 to 3.6 %, which ranks no
layout differently); copies of the PDKs' subcircuits with a threshold parameter
(copies of PDK code that changes with the PDK, and SKY130's subcircuit holds its
model cards); `mulu0` by `alter` for the current factor (it replaces GF180MCU's
mismatch of the current factor likewise); a finger's `w` (it moves the
narrow-width effects too, and SKY130's models are binned by width).

**Gradient netlists allocate unused internal names, ignoring case.** Splitting
fingers and adding gate sources must not alias a circuit's existing nets or
instances: an output named `XMN_f0_gradient_gate` used to become MN's gate too,
without an error. The netlister reserves the module's names before writing
fingers and sources, and uses the usual name when free, otherwise the first free
`_1`, `_2`, ... suffix. Nets and instances have separate name sets. For
extracted SPICE it reserves every token in each set, including ports and
continued lines; reserving model and parameter tokens too can only skip an extra
name. Allocation is deterministic and keeps the ordinary names where no
collision exists. *Rejected:* a fixed reserved prefix (legal circuit names can
still use it); rejecting collisions (a valid circuit can be simulated with
unused internal names); parsing all of SPICE just to find its names (reserving
tokens safely avoids introducing another parser).

**A block under test carries the places of its fingers, from its drawn cell.** A
gradient shifts each finger by where it is, which neither netlist says. So a
block under test that has a layout generator carries its fingers' places
(`Block.places`): for each, its device, its polarity and its channel's centre
from the cell's centre, in nm, and in an extracted netlist its SPICE instance.
They aren't part of the circuit, as `Block.origin` isn't, so a module's name,
its hash and the golden files don't change, and the circuit doesn't depend on
its layout. The runner gives them to the block under test after layout from the
extracted netlist's devices found in the cell that the block's layout action
drew, which the check and its planning read (see "An extracted netlist says
where each transistor is" in signoff.md; "Area, power and delay"), when a
simulation first needs them, once, so that a spec without a gradient test
doesn't make the cell for them. A block's check before layout reads no cells, so
its block under test has no places, and it leaves its gradient tests to the
check after layout ("A spec check before layout reads none of the block's
layout, ..."); a test's own check before layout that reads the cells
(`rules_for_tests.spec_check_report`'s `layout`) gives the schematic's block
under test the places of the fingers that `fingers.py` recognises in them, as
the low-offset OTA's comparison of its quads with a plain pair does. Under a
gradient, the netlister writes a schematic's MOSFETs a finger at a time, each
with its share of the junctions and shifted (above), and the blocks that a
placed block places in a subcircuit per instance (`<module>__X1`), as their
fingers are at different places; in an extracted netlist, which has a device per
finger, it shifts each finger on its line. A block without places can't be
simulated under a gradient: a target without a layout leaves its gradient test
Unchecked, as nothing of it is drawn ("A spec check before layout reads none of
the block's layout, ..."). Without a gradient, netlists are as they were.
Written a finger at a time, a device carries its current written whole within
1e-6 on both PDKs (the conformance test), and costs no time that shows: the
low-offset OTA's operating point on sky130A took 11 to 13 s split into its 70
fingers or whole, mostly loading the models, and 0.07 to 0.10 s on gf180mcuD. At
the low-offset OTA's sizes, the plain pair's figures before layout are within
0.1 % of those after; the quads', a thousand times smaller, are 2 to 10 % below
them, as the extraction adds the wiring's mismatch. *Rejected:* places as part
of the circuit (every layout change would rename the modules, and the schematic
would depend on its layout); places before layout in the block's own check, from
its drawn cell, as it had them until the owner's decision of 2026-12-05 (the
check before layout then depended on the layout's action: "A spec check before
layout reads none of the block's layout, ..."); drawing the layout whenever a
block under test is made (a spec without a gradient test would draw it for
nothing); the places of matched groups only (see above); devices written whole,
each with one shift at its centroid (a device's fingers are at different places,
and a quad's members' fingers on both sides would get its centroid's shift,
which a gradient across it doesn't give them).

**The matching presets keep their geometric checks; a spec bounds the block's
offset per unit of gradient.** For unit fingers, the worst difference of
threshold or current factor per unit of gradient is the distance between
members' centroids. Common-centroid and interdigitation checks bound that
geometry. Its effect on a circuit's offset depends on the devices' roles and
gains; the schematic's geometric declarations name no bench. The behavioral
bound therefore belongs to the spec's gradient measurement, independently of the
matching preset. *Rejected:* a geometric preset's bound on circuit offset (would
need a bench and a circuit-dependent conversion from geometry to behavior).

**Every spec assumes the gradients that `blocks/process.txtpb` states, and gives
each a tenth of its budget.** The blocks whose pairs or arrays are drawn to
cancel gradients, or plain by choice, have a gradient test: the low-offset OTA,
the preamplifier, the StrongARM, the double tail, the folded cascode and the
mirror bank (proposals/done/gradient.md's step 5). The size of a gradient is an
assumption about the process, not about a block: the blocks of one die see one.
So `blocks/process.txtpb` (`ledare.spec.ProcessGradients`) states it once, per
PDK, as `blocks/cdac/requirements/sar_adc.bzl` states what the converter gives
the blocks around its array, and every spec reads it there: 10 mV/mm of
threshold and 1 %/mm of current factor on both PDKs, each polarity a gradient of
its own in any direction, the low-offset OTA's assumption until now. Each spec
lets the change that each gradient causes be a tenth of its budget for the
random change, at 3 sigma (the offset's, or the mirror bank's error of a ratio),
as the low-offset OTA's did. It adds to the random change, which the spec's
Monte Carlo test still bounds by the whole budget, so that at worst, both
gradients in their worst directions add a fifth to it; the share is the same in
every spec, so that the specs weigh a gradient alike. A limit is that share over
the assumed gradient: of the comparators' 30 mV, 300 µm (µV of offset per mV/mm)
and 3 mV per %/mm; of the preamplifier's 15 mV, 150 µm and 1.5 mV; of the folded
cascode's 16.5 mV (1 % of its full scale), 165 µm and 1.65 mV; of the mirror
bank's 3.5 %, 350 µm/V (a ratio's error per V/m, 0.035 % per mV/mm) and 0.35 %
per %/mm; the low-offset OTA's as before. The core's `sensitivity` reduces keyed
measurements from the same sixteen prepared cases, the mirror bank's four
outputs' ratios, by key; each condition's measurement must have the same keys,
or the runner refuses it. A spec's docstring and its README say what its layout
and the other one give, the plain layout where it draws common centroids and the
quad where it draws a plain pair
([blocks/README.md](../../../blocks/README.md#gradients) lists them).
*Rejected:* each spec stating its own size, as the low-offset OTA's did (two
specs of one die could assume two processes, and a block could assume the
gradient that its picture passes); the PDK's descriptor, as above (it holds what
the PDK publishes, which has no gradient, and the size is ours); the framework,
beside the reducer's reference gradients (those are chosen for the simulator's
numbers, linear and above its tolerances, and happen to be the same sizes; the
assumption is the design's, which the framework doesn't make); a share per block
chosen by what its picture gives (it would pass whatever is drawn); the mean
offset's limit as the budget, a gradient being systematic on one die (its
direction and size vary from die to die, as a random offset does, and the
comparators' 5 mV mean limit is for the layout's own asymmetry); lowering the
Monte Carlo limits to four fifths of the budget, so that the gradients' shares
came out of it (a change of every spec's limit of its own, which the double
tail's 26.3 mV after layout on sky130A, over four fifths of 30 mV, would fail);
a separate gradient population per measurement, for the mirror bank's four
ratios (64 simulations of one operating point, where 16 give all four); a
measurement that returns a tuple or an array (its parts unnamed, where the keys
name the outputs that the limits' labels name).

**Published spatial mismatch coefficients inform, but do not calibrate, the
blocks' assumed gradient bounds.** The gradient proposal now records primary
measurements, their process and package, units and statistical meaning. Its
current format declares `gradients(...)` populations, which the runner reduces;
the historical spike remains labeled separately. The measured distance term
describes the spread of pair differences, whereas `process.txtpb` supplies a
deterministic gradient bound in any direction. Replacing that bound needs
applicable process and package data and an explicit coverage and budget choice.
The physical assumption and the numerical finite-difference reference remain
separate, even when their values coincide. *Rejected:* replacing SKY130 or
GF180MCU assumptions with another process's distance coefficient (neither
process nor coverage transfers automatically); interpreting a package-induced
percentage excursion as a percentage per mm (the spatial profile and derivative
matter); treating current-factor scaling as a mobility-only stress model (the
multiplier also scales charge).

## Deferred

- **Optimizer and gm/Id characterization.** Tools outside the blocks
  (decisions.md, "Strict scope, enforced by the build"): an optimizer that sizes
  a block by its spec's margins, and the devices' gm/Id characterization.
- **The reading test's designer half.** Step 0 of
  proposals/done/spec_reductions.md is a test of reading and writing a check of
  a spread over an input range, on a designer and on an agent that has read only
  the public docs. Its agent half was run on 2026-12-09, whose outcome the
  proposal's status gives, and its designer half was deferred when the lead
  closed the proposal that day. The words stand as they landed, `worst`,
  `points`, `greatest`, `least`, `peak_to_peak`, `derived`, `over` and `per`,
  though the proposal's open question 3 left all of them but `worst` open until
  the reading test had run. It can still be run, and a word that it renames is
  renamed as `every` was ("The format grows by additions, ..."): the old word is
  simply gone, with no refusal of its own.
- **A type that states a simulation's temperature.** What a thermal trip point,
  a curvature over temperature, or a trim found at one temperature and measured
  at the others needs, which no reduction over conditions gives
  (proposals/done/spec_reductions.md, open question 1). It revises what the
  public docs state of a type, that `plan` takes no condition, so it is a
  decision of its own, taken when a block needs it: a trimmed reference or an RC
  oscillator would ask for it and for the reductions together.
- **A figure at a named point of an axis**, `at(figure, temperature = ...)`, for
  a requirement stated against a reference (proposals/done/spec_reductions.md,
  open question 2). It waits for a requirement that needs what an instance's
  `at = pvt(...)` doesn't give: it is a lookup with rules of its own, that the
  point is in every kept group exactly once, and what a missing one does.
