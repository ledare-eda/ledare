<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: looks, a block's waveforms as tables

Status: done on 2026-12-11. Every [step](#steps) is built and merged on main,
the last, step 15, as #437, and each recorded its durable decisions in
`docs/internal/decisions/` as it landed (specs.md, netlists_and_simulation.md,
signoff.md, blocks.md and pdks_and_tools.md) and in the ngspice toolbox's
decisions. Step 15 changed after its research: a terminal's current is read from
0 V meters, not from the models' saves
([A device's terminal current](#a-devices-terminal-current)). Seven citations of
this proposal at its old path stay ([What stays open](#what-stays-open)).

It was proposed on 2026-12-10, from a design discussion with the lead, with its
steps. Its reading test ran the same day and renamed four of its words
([what it found](#what-the-reading-test-found)). Revised eight times the same
day after seven rounds of review of the design, four of them beside a review
from the seat of an agent building blocks, and then given
[how its code is laid out](#how-the-code-is-laid-out).

Ledare says whether a block meets its spec. It has no good answer to "what did
this node do". The spec reductions proposal stated the problem and left it to a
proposal of its own
([Down to the waveform](spec_reductions.md#down-to-the-waveform)); this is that
proposal.

It adds a **look**: a file in the spec's format that says which simulations to
read and which columns of their waveforms. Bazel builds it and writes Arrow
tables. A look reads from one of two places:

- **what the block already simulates**, a test of its spec or an activity of its
  sign-off, out of the block's own pools, solving nothing;
- **a pool of its own**, for a question that the spec doesn't ask: other
  conditions, another instance of a measurement, or a net that no type saves.

Four smaller changes come with it:

1. **A failed simulation becomes its call's status**, in every pool. A check
   then has a report where one analysis aborts, and a look shows what ngspice
   stored of it.
2. **A probe's path is written with a slash**, `DUT/tail`, in a bench as in a
   look.
3. **Path mapping is on in the project template**, so that a look's own pool can
   share sessions with a check ([which ones](#what-a-look-simulates)).
4. **Looks and sweeps may be checked in**, with every target that simulates
   tagged `manual` and one cheap check that isn't.

It is for agents first. A viewer comes later and separately, and would open the
same tables. A look reads and tables what was simulated. It doesn't simulate one
session again another way, which is what finding the cause of an abort often
needs, and it doesn't reduce what a solver's action writes
([Not proposed](#not-proposed)).

## What is missing today

- **A waveform has three readers, and none is made for exploring.** The
  verification view draws a type's figures and a call's saved curves, each curve
  thinned to 300 points, and keeps the calls whose curves fit a budget of 2 MiB
  that it shares with the figures (`ledare/view/spec/curves.rs`). A Python
  script on `data_run` runs the PDK's programs itself, outside Bazel. A pool's
  plots are Arrow files in Bazel's output tree, laid out for the runner: a file
  is named by its seed and index, in a directory named by its request's digest,
  and which measure and condition it is of is in binary requests.
- **Agents read the output tree.** The guide names a session's files
  ([simulations.md](../../simulations.md#what-every-simulation-keeps-of-its-operating-point))
  and gives nothing that reads them. A downstream project's agents filed that as
  a bug and wrote a reader of a check's extraction files. It also stops working
  with a remote executor: Bazel then downloads only the outputs that a build
  asks for by name (`--remote_download_outputs=toplevel`, its default), and a
  pool's plots are intermediate.
- **A net inside the block is in no plot of a spec's** unless a measurement type
  saves it as a probe. Otherwise it is in the operating point's capture alone,
  at one point, which only the Schematic tab shows.
- **A simulation that fails leaves nothing.** The solve program writes a
  session's directory whole or not at all, and Bazel keeps no output of a failed
  action. So a transient that aborts can't be looked at, and its pool's check
  has no report. Bazel caches no failed action, so every build simulates it
  again up to where it fails.

## A look

### The file

A look of the StrongARM, `decisions.look`, with a query of each kind:

```python
period = r().clock_period
slow = corners("ss") * temperatures(125)

look(
    queries = {
        "slow_decision": query(
            test = "decisions",
            where = slow,
            columns = [
                v("clk"),
                vod := v("outp") - v("outn"),
                power := -v("vdd") * i("VDD"),
            ],
            window = (period, 2 * period),
            doc = """
                Why the decision time is longest at ss and 125 degC: what the check simulated.
            """,
        ),
        "heaviest_activity": query(
            activity = "positive_at_0_8_of_supply",
            where = corners("ff"),
            columns = [v("outp"), v("DUT/tail"), i("DUT/M1.d")],
            doc = "What sign-off simulated of the activity that draws the most.",
        ),
        "tail": query(
            simulate = [bench().decisions],
            conditions = slow * sweep("common_mode", q("0.8 1")),
            columns = [v("DUT/tail")],
            doc = "The tail, which the decisions' type doesn't save: a pool of the look's own.",
        ),
    },
)
```

- **It is the spec's format with another root word.** The formulas, the
  condition words, `bench()`, `r()`, `p()`, `condition()`, `monte_carlo(...)`,
  `doc`, comments, the canonical text and the checker are the spec's
  ([bench_format.md](../../bench_format.md)). The crate that reads a bench and a
  spec reads a look as a third kind of file.
- **A query states one source**, `test`, `activity` or `simulate`, and
  optionally `columns`, `window`, `keep_bias_point`, `seeds`, `named` and `doc`.
  The first two take `where`; the third takes `conditions`. They are two words
  because they are two things: one chooses among calls that exist, the other
  plans calls. A query without `columns` gives its calls, their figures and, of
  the bias point, its devices, and no plot's table; `columns = []` is the same,
  and the printer writes neither. It is how a look reads the figures of a test
  whose plots it doesn't export, as a noise analysis's.
- **Nothing reads a look.** No spec, no bench and no measurement type does, so a
  look can't change a verdict. A spec still refuses a test with no expectations.

### A query of what the block simulates

`test = "decisions"` names a test of the block's spec, and
`activity = "positive_at_0_8_of_supply"` an activity of it, each as the spec
keys it. Either reads a pool that the block builds for its own checks. It plans
nothing and solves nothing of its own.

- **`where` chooses, and plans nothing.** It is written as conditions are. A
  call is exported where its condition agrees with one of `where`'s on every
  axis that its branch names, each product that a sum adds choosing by its own
  axes: `corners("ss") + temperatures(125)` exports each call at ss and each at
  125 °C. Without `where` every call is exported. One of its conditions that
  matches no call is an error, so a look can't come back empty by a misspelling.
- **It reads only what the pool saved.** An analysis's plot holds what the two
  kinds below state, and the operating point that every simulation keeps holds
  more ([below](#the-operating-point-that-every-simulation-keeps)). A term that
  a plot doesn't hold is refused by the check. Of a test, a query that states
  `simulate` can save it. Of an activity, nothing here can.
- **Its sessions are the check's own**, merged operating points among them,
  whatever a project's `.bazelrc` says. Building it builds the block's pool,
  which a build of the check already did.

**A test's query** reads the spec's pool: the schematic's, or the extracted
netlist's where the target says `postlayout = True`.

- **`where` is matched against the test's own conditions**, as the spec writes
  them, and not against what a call simulated at. They differ where an instance
  states `at = pvt(...)`: a test at `ss` whose measure states
  `at = pvt(corner = "tt", ...)` is found by `corners("ss")`. A test without
  conditions runs at one condition, the nominal one, which any `where` misses,
  however many calls a population gives it there.
- **The pool's outputs don't hold a test's conditions.** Its plan holds each
  call's id, which counts the condition's place in the test's full list, and its
  simulations hold what each simulated at. So the check and the tables' action
  resolve each test's list as the runner does, by its code, from the bench, the
  spec and the PDK's conditions, its sign-off voltage limits among them, whose
  cap on a supply can drop conditions or merge them. The place is the full
  list's, in a post-layout pool that runs a subset of it as well.
- `measure = "cycles"` keeps one of the test's measures, by its label; without
  it each is exported.
- It can read the fixture's nets and sources, and the nets that its type probes.

**An activity's query** reads the electromigration pool, which simulates each
activity at each condition of the block's use.

- **Its conditions are the use's, not the spec's**: MOSFET corner, passive
  corner and supply, at the one temperature of the requirements' lifetime, which
  needn't be any temperature that a test names.
- **Its circuit has no parasitics.** It is the schematic-level circuit that the
  layout's action gives, the block's devices and their connections, or the
  schematic's own of a block with no layout. It is never the extracted netlist,
  and `postlayout` says nothing of it.
- **Conditions that differ only in their passive corner may share one stored
  simulation.** `where` is matched against each condition, so each that matches
  has its own row in the tables, and several rows may name one plot.
- **It can read more than a test's.** Sign-off draws the block flat into the
  activity's testbench and meters each device's terminals with sources of 0 V.
  So the nets that the block's devices connect are the testbench's own, and a
  terminal's current is a source's: `v("DUT/X1/mid")` and `i("DUT/M1.d")` need
  no save, and a current is into the terminal.
- **The pool says which vector a path is.** The planner numbers the meters and
  names the flat nets from the testbench as it was before it drew the block
  flat. So it publishes each path's vector, beside which condition each stored
  entry stands for, as outputs of its first round that every later round carries
  on; a round that is copied runs no planner.
- **It is stored from two of its greatest steps before its last period**, which
  starts at its `stop` less its `period`, or whole where the compiler can't be
  sure of what ngspice stores (`ledare/toolbox/ngspice/compile/stored.rs`). Its
  plot starts where it was stored from. A window is in the transient's own time,
  where sign-off's reports count from the period's start. An activity that
  aborts before what was stored left no rows
  ([below](#a-failed-simulation-is-its-calls-status)).
- **Where the PDK doesn't list the check, the pool is empty**, and a query of it
  is refused.

### A query of the look's own

`simulate = [...]` plans calls in a pool of the look's own, as a test does. It
is for what the block's pools don't hold.

- **A measure is an instance of the bench**, `bench().decisions`, named by its
  name there, or `monte_carlo(bench().offset, samples = 30)` as a spec writes
  it.

- **Or the bench's instance with some parameters replaced**, with a label:

  ```python
  simulate = [
      top := altered(bench().function, levels = [q("3.06 V")], repeats = 1),
      small := altered(bench().kick, testbench(difference = q("1e-3 V"))),
  ],
  ```

  Each keyword replaces one parameter of the instance, its `at = pvt(...)` among
  them, and is typed as the bench's is. `testbench(...)` with no fixture
  replaces parameters of the instance's own fixture. It is how a look runs one
  level of an instance that runs 26, without restating the rest. What the look
  writes can't read the bench's formulas, so it writes a value where the bench
  names one; what the instance keeps, its other parameters and its fixture's
  expressions, is evaluated in the bench as before, at the call's condition.
  `monte_carlo(altered(...), samples = 30)` is a population of it.

- **Or an instance written whole**, of a type that the block's verification
  names and a fixture of the bench, with a label, as a bench writes one.

- **`conditions` are planned**, written as a test's are; a query without them
  runs at the nominal condition.

- **It reads the bench and not the spec.**

- **Its operating points and AC analyses merge among themselves**, as a check's
  do, so they are solved again even where a check solved the same ones
  ([below](#what-a-look-simulates)). To solve one alone is a target of its own.

In any kind of query, `seeds = [17]` keeps those samples of each Monte Carlo
population. Sample *k* is seed *k*, as in a check. It isn't `monte_carlo`'s
`samples`, which is a count, and it filters nothing else: a call of no
population is kept, and a gradient's cases aren't seeds. In a query of the
look's own each kept sample is planned whole: its session, which is its PDK's
chunk of seeds, and its search's every stage.

`named = ["code 3071"]` keeps the plots of the simulations that their type named
so ([below](#a-look-and-its-measurement-type)), in any kind of query. It chooses
what is exported and plans nothing, and a name that no simulation has is an
error.

### Columns

A column is an expression over the vectors of one plot, evaluated row by row.

- **Terms name a vector.** `v("outp")` is a net's voltage and `i("VDD")` is a
  voltage source's current, each of the fixture by its name. `v("DUT/tail")` is
  a net inside the block under test, by its path
  ([below](#a-probes-path-is-written-with-a-slash)). In an activity's query and
  in a query of the look's own, `i("DUT/M1.d")` is the current into a device's
  terminal, the device by its path and the terminal as a pin is written, as the
  schematic writes `M1.d` of a pin and of the net named for it; `v("DUT/M1.d")`
  is the voltage at that terminal, the net that it is on before layout and the
  mean of its units' nodes after it, which a look reads where it is named and
  saves not, its saves holding nets alone
  ([names_and_terminals.md](../names_and_terminals.md), step 5; it was that net
  until then). In a query of the look's own `i` is the sum of the terminal's
  meters' currents ([below](#a-devices-terminal-current)). A test's query can't
  read a terminal's current, which no check saves, and the check says to
  `simulate` it.
- **A term is the plot's vector as ngspice saved it**, or a terminal's meters'
  sum. A source's current is the current into its positive terminal, so a
  supply's is negative while it sources
  ([simulations.md](../../simulations.md#what-every-simulation-keeps-of-its-operating-point)).
  The library's operating point type gives the other sign; a look doesn't.
- **The arithmetic is the formula language's**, as it stands when this is built:
  its operators, `abs`, `exp`, `ln`, `log10`, `max`, `min`, `sqrt` and `to(...)`
  (`ledare/quantity/evaluator.rs`), and its units, so the checker types `vod` in
  volts and `power` in watts before anything simulates. This proposal states no
  rule of decibels; #395 proposes those, and a column follows whatever the
  language then says.
- **One rule admits a word: row *i* of its result reads row *i* of its operands
  and nothing else.** Every word above passes. A crossing, a settling time, an
  integral, a derivative, a filter, a spectrum and an unwrapped phase don't:
  they read along the axis, which is a measurement type's to do. Nothing pairs
  two plots either, as their solvers' points differ.
- **An AC plot's vectors are complex.** `+`, `-`, `*`, `/` and a whole power
  take complex values. Four words take one and give a real: `abs(x)` its
  magnitude, as numpy's does and as the gain types compute it; `phase(x)` its
  phase in degrees, within −180 and 180; `real(x)` and `imag(x)` its parts. The
  last three are new, and a look's alone, as `v` and `i` are
  ([below](#how-the-code-is-laid-out)). `min`, `max`, `exp`, `ln`, `log10` and
  `sqrt` refuse a complex value. A complex column is written as its two parts.
- **An expression has a name where it is computed.** A formula at the top of the
  file names one that isn't exported, `t = v("out") / v("inp")`. A label in
  `columns` names one that is, `loop := t / (1 - t)`. A column may read a
  formula or a column before it. A bare term needs no label and is named by its
  vector. Two columns of one name are refused.
- **A query exports every plot that its calls' types planned**: of a transient,
  an AC analysis, a DC sweep and an operating point, each its own table, and
  `plots.arrow` says of what. It names no kind of analysis. A noise analysis's
  plots, its spectra and its totals, are the exception: they hold no vector that
  a term names ([Not proposed](#not-proposed)), so `plots.arrow` lists each with
  no file, and a query whose calls run noise alone gives their calls and figures
  and no plot's table, and is refused if it states columns. Its columns and its
  window are held to every kind that its calls run, as the first stage's
  planning shows it: a window in seconds over a frequency axis, or `max` of an
  AC vector, is refused, and the fix is to narrow the query, usually with
  `measure`. The check holds it where it plans that stage
  ([The target](#the-target)), and the tables' action holds it always, of every
  stage, by the query's name. A type that adds an operating point adds a table
  to a query; one that adds an AC analysis to a transient's has the check refuse
  the queries that it would change. A type that runs both in one call can name
  its simulations ([below](#a-look-and-its-measurement-type)), and a query
  chooses them with `named`. `keep_bias_point = True` reads the operating point
  that every simulation keeps instead
  ([below](#the-operating-point-that-every-simulation-keeps)).

Computed columns are the last of a look to be built ([steps](#steps)). An agent
that analyses a waveform needs numpy anyway and can export bare terms. A column
earns its place where no script reads the table: a person, a viewer, a
checked-in look whose figure is a derived quantity, and a smaller download from
a remote executor.

### The window

`window = (start, stop)` limits the exported rows to a range of the axis, in the
axis's unit: the second clock period above. It is of a transient's time or an AC
analysis's frequency, which only rise. A plot without such an axis, of a DC
sweep or an operating point, is exported whole. The rows are the solver's own,
from the last at or before `start` to the first at or after `stop`, so that a
reader can interpolate at either end. Without it every row that was stored is
exported. A window that lies outside what a completed plot stored is refused
when the table is written, with the range that was stored. Of an aborted plot it
gives the rows stored within it, and none where the abort came before `start`.

It is applied when the table is written and changes no simulation
([Not proposed](#not-proposed)).

### The operating point that every simulation keeps

Every simulation keeps an operating point after its analyses, with each device's
listed quantities
([simulations.md](../../simulations.md#what-every-simulation-keeps-of-its-operating-point)).
Today the Schematic tab shows it and nothing gives it as numbers. A query reads
it with `keep_bias_point = True`, in any kind of query, in place of its calls'
analyses' plots. This proposal calls it the capture, as the code does; a user
knows it as the bias point.

- **It is one row for each simulation and seed**, so a call of several
  simulations has several plots of one row.
- **It holds more nets than an analysis's plot, and not all.** It holds the
  voltages that the deck's analyses save of nodes that are connected, the
  currents that they save of sources, and the voltage of the nets inside the
  block that the deck could name: on a schematic every one but those whose path
  is too long for ngspice, and on an extracted netlist the schematic's nets that
  resolve to a node, no piece of a wire among them. An activity's holds its flat
  testbench's nets. A term of one of these needs no save, and in a pool of the
  look's own it adds none.
- **A term is found as the pool binds it**: by the stage's index's bindings of
  the schematic's nets in a spec's pool or the look's own, and by what the
  electromigration pool publishes of its vectors. One that the capture doesn't
  hold is refused when the table is written, by its name.
- **It is not time 0 of a transient.** It is solved at the sources' DC values,
  at the tolerance of the deck's last analysis, as the guide says.
- **`devices.arrow`** has a row for each quantity of each device of each
  captured simulation, as the session's result lists them. The result holds a
  quantity's name, its value where it has one, and no unit, and the Schematic
  tab shows only some, so the step states one unit for each quantity that a
  listing can hold, in one place that the tab reads too. After layout a device
  is named by the schematic's path where the layout's annotation places it, as
  that tab's join does, and by its card's otherwise; its card and its piece stay
  in the row, as several cards may be of one schematic device. A query of the
  bias point may state no columns, and then gives this table alone.
- **Where the capture's operating point wasn't found**, which fails no session
  and which its listing says, its row is there and holds no values.
- **A capture that follows an aborted analysis in its reading of the circuit**
  is marked as failed after it, as an analysis is
  ([below](#a-failed-simulation-is-its-calls-status)).

It is the cheapest answer to "where does this circuit sit", and it sets a
measured operating point beside the one that the same deck kept.

### The target

```starlark
load("@ledare//ledare/spec/look:look.bzl", "ledare_look")

ledare_look(
    name = "decisions",
    src = "decisions.look",
    block = "//blocks/strongarm",
    pdk = "gf180mcuD",
    reads = ["spec", "electromigration"],
    plans = True,
    simulation_stages = 4,
)
```

The file says what to read. The target says of what: `block` is a block, a
variant or a sweep's variant, and `pdk` one of its PDKs. Every target is
`testonly`.

- **The target states its sources**, as Bazel must know a target's inputs before
  any action reads the file. `reads` lists the block's pools that its queries
  read, `"spec"` for tests and `"electromigration"` for activities. `plans`
  declares a pool of the look's own for queries with `simulate`. The check holds
  the file to them both ways: a query whose source the target doesn't state is
  refused with what to add, and so is a stated source that no query uses, which
  would build a pool for nothing.
- **`simulation_stages`** is the look's own pool's, and one is enough unless a
  measure's type searches. Then it is the count that the type needs, which the
  block states too, as a sweep states it ([sweeps.md](../../sweeps.md)).
- **`postlayout = True`** reads the spec's extracted pool for tests, and gives a
  pool of the look's own the extracted netlist. It changes nothing of an
  activity's query in the same file, and a target with neither a test's query
  nor a pool refuses it. A block with no layout has no such pool, and a look
  that asks for it fails to build, naming the target that isn't there. The
  schematic's and the extracted netlist's side by side are two targets of one
  file.
- **The block's pools are named, not found, and stay private.** A block's
  provider carries none of its pools, so the macro derives their labels from the
  block's and the PDK's names. `ledare_look` is defined in the package where
  `ledare_block` and `ledare_sweep` are, `//ledare`, in a file of its own beside
  `ledare.bzl`, and loaded through a file of its own as a sweep's is. A symbolic
  macro's target is visible to what it states and to the package that defines
  the macro, so a label that the look's macro derives is checked from there, as
  a sweep's are, and no pool's visibility changes.
- **A pool of the look's own takes what its block's check's pool takes**: the
  block, its schematic's or its extracted netlist with the layout and LVS that
  the second needs, and the files of its child forms where it has them. A
  sweep's variant passes no child forms today, so the look's macro is where that
  is added.

| Target | Builds | Simulates |
| -- | -- | -- |
| `<name>_check` | A test: the file's check against the bench, the spec, the PDK's conditions and the target's sources, and the first planning round on the schematic's netlist of each pool that a test's query or a query with `simulate` reads, where that round draws no layout. | No |
| `<name>_plan` | Each query's calls, with each one's id and its condition as written and as simulated, and the simulations of each one's first stage, from the first planning round of the pool that it reads. Where the target plans a pool, each first-round session with its request's digest and whether the block's check plans it too. A search's later stages are listed as not yet planned. | No. It builds what a first round needs: a layout, its extraction and its LVS after layout; the layout's circuit, which an activity's pool reads of a block with a layout; and a child's layout and extraction where a variant's children's forms are extracted, or a grandchild's through a child's own forms. |
| `<name>` | The tables. | A pool of the look's own, and the block's where they aren't built. |
| `<name>_python` | Runs a script with PyArrow on the tables, building them first ([below](#pyarrow)). | As `<name>` |

`<name>_check` is the only one that isn't tagged `manual`, so it draws nothing.
It proves the names, a test's `where`, the columns' units, each path that the
schematic has, and, where it plans a pool's first round, each term that the pool
must have saved and the kinds of analysis that the columns and the window meet.
It plans no round that would draw: none of a variant whose children's forms are
extracted, whose schematic round reads a child's extracted netlist. Nor does a
schematic round hold the calls of a test that the schematic's check leaves to
the check after layout, as the StrongARM's `gradient`, which needs the drawn
layout. What it doesn't prove the tables' action holds when the look is built,
each by the query's name: those queries' terms and kinds, an activity's `where`,
a path that only the extracted netlist has, and anything that a search plans
after its first stage.

### The tables

The action that writes them reads the look's file and the bench, and, of each
pool that a query reads, its plan with each invocation's history, each stage's
simulations and index, and its results' directories. For a test's query it also
reads the spec and the PDK's conditions, and for an activity's the spec. Of a
spec's pool or the look's own it also reads the collected extractions. Of the
electromigration pool it also reads what that pool publishes of its entries:
which conditions each stored entry stands for, and each path's vector. The look
doesn't rebuild those with the planner's code, as Ledare's code names no PDK's
planner. A look whose queries all state `simulate` reads no spec.

`<name>` is the action's output, a directory of Arrow IPC files. The metadata of
`calls.arrow`, `figures.arrow` and `plots.arrow` states the block and the PDK,
and that of each `plots/<n>.arrow` will from step 12: a plot's file is written
by the plots' writer, which the solver's kernel links, so a key of its own
changes every session, and step 12 changes that writer anyway.

- **`calls.arrow`**: a row for each call that a query exports or plans. Its key
  is the query and the call's id: the runner's
  `<test>/<index>/<measure>/<sample>`, or an activity and its condition's place
  among the pool's. That place is the build's: an edit that adds a condition
  moves it, so a comparison across edits goes by the activity and the condition.
  Its columns are the pool and the netlist that it was simulated of; the measure
  or the activity; the condition as it was written and as it was simulated,
  which differ where an instance states `at = pvt(...)` and where a stored entry
  stands for several passive corners, each as corner, passive corner,
  temperature, supply, the block's own axes and gradient; and the seed.
- **A call's status** is `measured`, `refused` where its extraction was,
  `aborted` where an analysis of one of its simulations was, or `failed after`
  where its analyses only followed one that aborted in the same reading of the
  circuit. A call of several simulations is `aborted` where any of them is, and
  each of its plots says in `plots.arrow` what became of its own analysis. With
  the status are the error's words, the tail of the log, and, of `failed after`,
  the plot of the analysis that aborted, which may be another call's or another
  test's.
- **`figures.arrow`**: a row for each field of each call's result, as its
  measurement type extracted it. Its columns are the call, the field's path as a
  spec writes it, `cycles[1].reset_low` or `voltages["tail"]`, its kind, and its
  value: a quantity's number and unit, a number, a boolean as 0 or 1, or a
  string's text. A figure that its type left unset has a row with no value. An
  activity's call has no figures: what sign-off reads of it is in its report.
- **`plots.arrow`**: a row for each plot of each call. Its key is the call and
  the plot's stage, simulation and analysis, and its role, as a noise analysis
  writes two plots, its spectrum and its totals (the stage's index's
  `Outputs.noise_totals`). Its columns add the simulation's name where its type
  gave one ([below](#a-look-and-its-measurement-type)), its seed, its session's
  digest, its number of rows, what became of its analysis, and its file.
- **`plots/<n>.arrow`**: one query's columns and window of one stored plot: its
  axis and each column as float64 in its unit, in the format of a simulated
  plot. Within a query, calls that share a stored plot name one file. Two
  queries never share one, as their columns or windows may differ.
- **`devices.arrow`**, of a query of the capture
  ([above](#the-operating-point-that-every-simulation-keeps)).

Every call has a row whatever became of it
([spec_reductions.md](spec_reductions.md#down-to-the-waveform), "Every planned
call has a status"). Values are the solver's doubles; nothing is thinned.

### A look and its measurement type

A test's query and a query of the look's own read a measure, whose type does
what it does in a check.

| Stage | Whose | What it does |
| -- | -- | -- |
| Plan | The type's | Which analyses, with what stimulus, stop and step. |
| Columns | The look's | Combine the vectors of one plot, row by row. |
| Extract | The type's | Figures along the axis: crossings, settling, interpolation. |
| Reductions | The spec's | Across calls: `worst`, `sigma`. |

- **A look reads the plots that the type reads.** A query of the look's own may
  save one more net ([below](#saving-a-net-that-the-type-doesnt)). No query
  changes the analysis: other stimulus is another instance of the type.
- **A call is often several plots.** The StrongARM's `threshold` is a search of
  three stages and four transients. A query exports each, with its stage and its
  simulation's place in `plots.arrow`.
- **A type may name its simulations.** What "simulation 7" is, code 3071 or the
  level at 3.06 V, only the type knows. A type states a name with a simulation
  when it plans it; the name travels with the stage's simulations and isn't in
  the deck, so no request changes, which the tool that compares pools across
  commits holds. It is optional, and a plot without one is known by its place.
- **A look can't plan one simulation of a call.** A measure that plans 24
  searches plans them all. The way to fewer is `altered(...)` with fewer of
  them. `named` chooses which of them a query exports, of those that their type
  named.
- **The type's figures stand beside the plots**, in `figures.arrow`, so
  `decision_time` is next to the waveform that it was read of.
- **A column can prepare a figure's input and can't compute the figure.** The
  loop gain type computes `T / (1 - T)` of its response and then finds where it
  falls to 1; a look can write the first and not the second. Where a look's
  arithmetic and a type's differ, the type's figure is what was judged.
- **A figure that a spec should hold is a type's.** A look can show the least of
  `v("DUT/tail") - v("DUT/ref")`; for a spec to hold it, a type bounds it.

### What a look simulates

A query of a test or an activity simulates nothing: it reads the block's pool.

A pool of the look's own is planned by the runner as a check's is, and compiled
by the PDK's compile program as a check's is. A solver's action is reused where
its session's request is the same bytes, its models, solve program and platform
are the same, path mapping is set
([below](#path-mapping-in-the-project-template)), and a cache that the build
reaches still holds it. A session's request is its deck, its tables, its listed
devices, its outputs and what it reads back
(`ledare/toolbox/ngspice/compile/batch.rs`). So whether such a pool shares a
check's session is a matter of the deck:

- **A transient, a DC sweep or a noise analysis is a session of its own**,
  whatever else its stage holds. A query that names a check's measure at one of
  its conditions gets the check's request, and its session where the rest holds.
- **A Monte Carlo sample's session is its PDK's whole chunk of seeds**,
  whichever samples are planned, so one sample of a transient population gets
  the check's request too.
- **Operating points and AC analyses merge**, those of one stage whose decks
  differ only in their sources' DC values, in the order of their digests
  (`ledare/toolbox/ngspice/merge/lib.rs`). A look that plans fewer of them than
  a check gets another session, and it solves. The merge holds each member's
  results to be the same, to the bit, whatever shares its session.
- **A saved net is in the deck.** A look that saves one more gets another
  session for each simulation that saves it.
- **A meter is in the deck too.** A metered simulation never shares an unmetered
  session, and merges only with those of the same meters
  ([A device's terminal current](#a-devices-terminal-current)).

For either kind of query:

- **Changing `columns` or `window` solves nothing** while the nets that it saves
  and the terminals that it meters stay the same. Only the action that writes
  the tables runs again.
- **The tables are the target's declared outputs**, so a build that names the
  look downloads them from a remote executor, and no plot or session result of
  the pool. What an action that runs locally reads still arrives: the removal of
  a pool's stale results runs locally and reads the pool's requests, which step
  5 measured at 164 files and 1.47 MB of the StrongARM's spec pool.

`<name>_plan` shows a pool's sharing before anything solves: a session whose
digest the block's check also plans is one that a cache can answer.

### Saving a net that the type doesn't

In a query of the look's own, a term of a net inside the block that the
measure's type doesn't probe adds a save to that measure's simulations.

- **It travels beside the type's probes, not among them.** A stage's simulation
  gains a list of its own for a look's saves, which the compile program appends
  to the deck's saved vectors and binds in the stage's index as a list of its
  own. An empty list leaves a request's bytes as they are, so no check's session
  changes; the tool that compares pools across commits holds that.
- **The type doesn't see it.** The runner gives a type's program the probes that
  its simulation named, as today, so its result is what it was. A type's results
  hold every probe that they are given as a voltage (`measurement_type.py`), so
  a look's save among the type's probes would reach it.
- **The exporter reads it** through its own binding, in every stage of the call.
- **A PDK's compile program** takes the list as part of the compile contract
  (`ledare/sim/compile/compile.proto`).
- **A device's terminal current is read from 0 V meters** that the deck compiler
  adds, whose currents it saves ([below](#a-devices-terminal-current)).
- **In a postlayout look a path may name a node that only the extracted netlist
  has**, a piece of a wire such as `DUT/opb.t3`, which the walk of an extracted
  block's cards finds today and the schematic's refuses. A bench can't, as its
  paths are read on both netlists.

### A device's terminal current

In a query of the look's own, `i("DUT/M1.d")` is the current into a terminal of
a device inside the block, in the sign that an activity's query reads. It is
read from 0 V meters: the deck compiler moves each card pin that makes up the
terminal onto a node of its own, joins that node to the one that the pin was on
through a 0 V source in the testbench, and the term is the sum of the sources'
currents.

- **The models' saves don't give it.** Both pinned PDKs wrap a MOSFET in a
  subcircuit cell, and ngspice-47's BSIM4 names no gate, source or bulk current.
  Its drain current, `[id]`, is the static channel current, unsigned, without
  the currents that charge the device's capacitances: on the inverter's
  switching edges it was 25 % from a meter's, on the StrongARM's input pair
  during a decision 60 %, and in an AC analysis it is a constant. A save of a
  name that a device hasn't loses every vector of its plot. A resistor's or a
  capacitor's cell's pin current is a sum of its inner elements' in signs that
  no table records. A meter needs none of that: a MOSFET's four terminals'
  meters summed to zero within 1e-16 A in transient, AC and DC analyses on both
  PDKs. Sign-off's activities meter so (`em_plan.rs`, `metered_transient`).
- **The meters reach the deck as a break's probe does**
  (decisions/netlists_and_simulation.md, "A break moves a device's terminal onto
  a node of its own, ..."). The meter is placed on the schematic device's
  terminal before the writer expands a device under a gradient into its `_f<i>`
  cards, which share the meter's connection; under a threshold gradient the
  writer inserts a source in the gate's path of each finger of the gradient's
  polarity alone. Each module on the path gains each pin's node and, where it
  isn't a port already, the node that the pin was on, as ports, in a copy of the
  module named by its content, so that no instance off the path shares the edit;
  instances whose edits are the same share one copy: `copied_with`
  (`ledare/toolbox/ngspice/compile/adapt.rs`) reuses a module of the copy's name
  whose content matches, and refuses one whose content differs. Instances' and
  devices' names stay as they were, so a Monte Carlo sample's draws, which
  `mismatch.rs` keys by the instance path, the device, the unit and the
  parameter, are the check's. The testbench gains one 0 V source for each pin,
  its positive side on the node that the pin was on and its negative side on the
  pin's node, so that its current, ngspice's `i(V)`, is the current into the
  pin. The compiler saves it as it saves a fixture's source's current and binds
  the pins' sources to the term; in an AC analysis the sum is of complex values.
  The sources are in the testbench because extracted cards hold no voltage
  source and the compiler's save grammar reads a source's current at the top
  level alone (`ledare/toolbox/ngspice/words/names.rs`). Of an extracted pin,
  the node that it was on is the card's node as the extraction names it, its
  piece suffix and all; the schematic's net says only which terminal the pin is.
  Pins on one node share that node's port, each with a node and a source of its
  own.
- **A probe or a look's save of a node that a meter lifts keeps its name.**
  Probes and a look's saves are resolved on the fixture as it is written. Where
  a meter carries a node that one of them names up as a port, its vector is that
  node's in the testbench, the meter's positive side, which the compiler binds
  under the probe's or the save's own name; the save and binding walks refuse a
  port of an instance today (`ledare/sim/compile/probed.rs`,
  `ledare/toolbox/ngspice/compile/bindings.rs`). The resistor preamp's
  `recovery` measure probes `DUT/tail`, on which `M0.d` sits, so a meter of
  `i("DUT/M0.d")` in a look of `bench().recovery` lifts the node that the
  measure reads.
- **Before layout** a device is one card, its fingers `nf` and its units `m`
  with it, or a gradient's `_f<i>` cards, which share the pin's node, so that
  one meter meters their sum; no look plans a gradient's case. The term's walk
  shares the break's instances and schematic lookup
  (`ledare/sim/compile/terminal.rs`), with pin rules of its own: a MOSFET's `d`,
  `g`, `s` and `b`, a PDK resistor's `a`, `b` and `body`, and a PDK capacitor's
  `a` and `b`. It refuses any other kind of device.
- **After layout a MOSFET's terminal is metered only where every finger and its
  pin is identified**, and a passive's terminal is refused. The fingers are the
  cards that the block's places name (`Place`), as the break finds them
  (`ledare/sim/compile/cut.rs`). A finger's gate and body are found by their
  position in the card, each required on the device's net; its drain or source
  by net, exactly one of its two channel pins on the terminal's net, as an
  extraction swaps some fingers' drain and source (4 of the StrongARM's M1's 8).
  A pin's node is matched against the device's net as the block's schematic
  names it once its instances are flattened, as `net_names::net` strips the
  extraction's piece suffix and resolves no port through the instances. The term
  is refused, by path and reason, of a device that no place names, of a finger
  that two places name or whose pins don't match so, and of the drain or the
  source of a device whose drain and source share a net (the StrongARM's MD7 to
  MD10), whose gate and body are metered as any device's. That the places name
  every finger of a device is checked where they are made from the block's
  extraction (`ledare/spec/dut/places/places.rs`); the compile program meters
  the fingers that they name. A passive's cards are named by the block's units
  (`Unit`), a record of which cards vary with it for mismatch: two parallel
  passives of a kind take their cards by the order of their paths and the
  cards', which says nothing of which card is whose, and a passive written as
  cards in series would need a mapping of its ends. Of the StrongARM's M1's
  drain at 1.6 ns, the attributed meters gave +1.54e-4 A, each card's own drain
  meter with the swaps ignored −5.3e-5 A, and the fingers' signed `[id]`
  +2.51e-4 A.
- **A metered deck is a request of its own.** It never shares an unmetered
  session. Its operating points and AC analyses merge under the shared-deck rule
  (`ledare/toolbox/ngspice/merge/lib.rs`), so only with those of the same
  meters. A kept Monte Carlo seed plans its PDK's whole chunk of seeds, metered.
  A query's terminals go through `gather` into every stage of a search, as its
  saves do, and are resolved against each stage's deck. `named` chooses what is
  exported and plans nothing, and reordering a query's columns or changing its
  window leaves its saves and terminals, and so its requests, as they were.
- **A metered transient solves on SPARSE**, and the operating point kept after
  it follows that rule, as an activity's metered transient does
  (ledare/toolbox/ngspice/docs/decisions.md, "An activity's metered transient
  solves on SPARSE, ..."): a net that joins meters alone is the sum of their
  currents, which KLU's pivot tolerance left up to 59 nA from zero beside 6.6
  µA, and a few meters can cover every pin of a net of few terminals. A metered
  simulation's operating points, DC sweeps, AC and noise analyses keep their
  solvers. SPARSE's cost on an extracted netlist depends on the netlist: the
  resistor preamp's extracted recovery transient, metered at M0's 16 fingers,
  took 2.13 s on it against 1.72 s unmetered on KLU, where the toolbox decision
  found twice KLU's time or more on others. Whether KLU would do for a metered
  transient is a question for later, should that time call for it.
- **A metered query's figures can differ from the check's.** For the same call,
  a query that only saves nets keeps step 9's equality of figures. A meter
  changes the circuit's matrix, and a metered transient its solver, so a metered
  query's figures can differ from the check's and a search of it can take other
  stages: on the inverter on sky130A, with four meters, the crossing times
  agreed to 9 digits and `v(out)` moved by up to 9.4 µV. Its `figures.arrow`
  holds what the measurement type extracted from the look's own pool. Step 15
  compares representative numeric figures with the check's to tolerances stated
  in their units, and promises no bound beyond them.
- **Where it is refused, and how a meter fails.** A test's pool meters nothing,
  so a test's query refuses the term, and the check says to `simulate` it; an
  activity's query reads its pool's meters, as it does today. A simulation that
  breaks a loop refuses a meter, as the compile contract refuses a save there:
  its two runs quiet every other source and its result is the loop gain. A query
  of the look's own with `keep_bias_point = True` refuses it, as it plans no
  meter: a meter can carry an internal node of the block, the one that its pin
  was on, up to the testbench, out of the block's nets by which a query of the
  bias point finds its terms, so the capture of a metered deck could lack them;
  a pin on a port of the block carries nothing up. An activity's query of the
  bias point reads the meters' currents that its pool publishes, as it does
  today. A noise analysis's plots have no table of it, as of any term
  ([Columns](#columns)); a call's other plots have one. `spec_runner plan`
  refuses a terminal's path, its device's kind and its pin's name before any
  type runs, before layout and after it, where it walks the extracted block's
  source schematic, as a break's terminal is; the compile program refuses what
  the extraction alone decides, a finger's mapping and a passive after layout,
  and its action fails with the path and the reason. A meter's vector missing
  from a plot fails the build with the binding's or the save's words and is
  never a recorded failure; a circuit's abort is step 12's record, its member,
  its seed and the analyses that followed it `failed after`.
- **A type's trap transient can ring in a terminal's current**: a capacitive
  branch's current can alternate from point to point while its node is flat, as
  ±31 µA at the inverter's NMOS gate in the research, and as `i(VVDD)` can. The
  look shows what was stored.
- **The static channel current isn't `i`.** `sign(vd − vs)·|[id]|`, the hot
  carrier check's `channel_current`, agreed with a meter to within 4.5 pA in the
  research's DC sweeps and needs no meter; another word could offer it later.

## A failed simulation is its call's status

Today a session fails where ngspice doesn't find an operating point or aborts an
analysis
([simulations.md](../../simulations.md#when-an-analysis-doesnt-complete)), and
its action with it. This proposal keeps the judgment and changes what carries
it. A simulation isn't supposed to fail, and where one does the next thing to do
is to find out why; the record is for that, and nothing here reads data out of a
session that failed.

### What the solve program writes

- **Which failures.** The bundled ngspice states on its error stream when an
  analysis starts and what became of it, and of an abort, the error by which it
  failed. Where it states that one aborted of a failure of the solve at its
  condition, the kernel records it and exits 0: a singular matrix (E_SINGULAR),
  an iteration limit (E_ITERLIM) and a time step too small (E_TIMESTEP), the
  errors that step 12 found of each abort of the circuit's. An analysis whose
  operating point isn't found is such an abort, of its iteration limit, and is
  recorded as one: after layout it is the failure that a block meets most, and a
  merged session's member's states `op aborted 103` as a session of its own
  does. Which abort is recorded goes by what ngspice says failed, never by where
  its words fall: an abort of any other error fails the action, ngspice's own
  line first, as a device's model parameter that its setup refuses (E_BADPARM)
  and a saved vector that the circuit hasn't (E_NOTFOUND), which the first
  version of step 12, recording every abort and taking every line within its
  bounds for its own, recorded and cached as the circuit's. Each of ngspice's
  other errors stays its action's failure until it is shown to be the circuit's
  ([open questions](#open-questions)), an analysis that started and has no
  outcome among them. So do a deadline, a machine's fault, a caller's mistake, a
  deck command that the kernel refuses, an analysis interrupted or resumed, and
  output that the kernel can't read. None of those is cached.
- **Which analysis.** A request lists its plots' files, which isn't the order
  that its deck runs in: a deck runs seed by seed, a merged one runs its members
  within each shared part, and a noise analysis writes two files. So the compile
  program states, in each request, the sequence of its deck's analyses as the
  deck runs them: each one's command, its member, its seed, which reading of the
  circuit it belongs to, and the plots that are its own. The kernel binds
  ngspice's statements to that sequence, command by command, and fails the
  action where they don't agree. The capture isn't in the sequence, as its
  statements go to its own log. The kernel doesn't go by which plot was written
  next, as its error's words do today: an analysis that aborts may write none.
- **What the record explains.** The deck runs an analysis's own output commands
  whatever its outcome: its `write`, and of a noise analysis the step to its
  first plot, that plot's `write`, the step to its totals and theirs. ngspice
  states an analysis's start and outcome and each raw file that it opens. Where
  a `write` opens none it gives no such statement, though it may print an error,
  so the compile program ends each analysis's output commands with a statement
  of their end. Of an abort that the kernel records, what ngspice says from the
  analysis's start to its outcome is its own, and of its output commands only a
  `write`'s words that it found nothing to write; any other error line, among
  its output commands too, fails the action. A model's error that ngspice prints
  within an analysis that then aborts of one of the recorded errors falls within
  those bounds and fails no session, so that its call fails at its condition:
  the first abort of a reading of the circuit keeps it in its record's words,
  and a later analysis of that reading, which is recorded as having followed the
  first, carries the first's words and the log's tail, where the error may be
  cut off. ngspice states no model's error apart from the analysis's outcome,
  and telling them apart would reach each device's setup and evaluation for a
  case of two faults at one condition. What lies outside, the capture, its
  listing, a read-back, a reload, and the next seed's setup, is scanned as
  today. ngspice exits with its last analysis's status, so where the last
  analysis is a recorded abort a normal exit with that status is its, and no
  fault.
- **What an aborted analysis leaves of its plots.** Its `write` runs on whatever
  plot ngspice then holds. Of a recorded abort a plot counts as not written only
  where the kernel can tell that there was none to write: ngspice opened no file
  for it and said that it had nothing to write, or the file's header names
  another kind of plot than the analysis's, as the constants that a `write`
  gives where no analysis's plot exists, or the header has no points. The file's
  structure and its payload are checked before either of those two, so a file
  that is cut short fails whatever its header names, and a whole plot of another
  kind is set aside though its vectors aren't the table's. A header can't tell
  two plots of one kind apart, so a plot of the analysis's kind is taken for its
  own, and is held to its table's vectors as any plot is. A file that couldn't
  be opened or written, one that is malformed, and one of the analysis's kind
  with other vectors than its table's fail the action as today, within an
  abort's bounds as outside them. So do any other error line and any other exit
  that isn't 0, a signal's among them.
- **What follows it.** Every analysis after a failed one in the same reading of
  the circuit is recorded as failed after it, and so is the capture that the
  reading keeps. A seed reads the circuit again, so the analyses of later seeds
  stand. In a merged session of several operating points, one that fails takes
  those after it.
- **The record.** A session's result gains its failed analyses, each named by
  the plots that are its own, which a stage's index gives of each simulation, so
  that a reader of a pool finds it with no request in hand. With each are
  whether it aborted or followed an abort, and then which abort's plots,
  ngspice's words of it, and the tail of the log.
- **The plots.** Every plot that the request names is written, as Bazel needs
  and as the plot's rule holds: its request's table exactly. A completed plot is
  as today. A failed analysis's plot holds the rows that ngspice wrote of it and
  a mark in its metadata. It holds no rows, and the mark, where it counts as not
  written: an analysis that never started, or a transient that is stored from a
  later time and aborted before it. No file is empty: a file of no bytes stays
  what readers take it for today, no plot.
- **The capture's own failure is untouched.** The operating point that a deck
  keeps after its analyses already writes a marker where it isn't found, and
  fails nothing.
- **A session is still written whole or not at all.**

### What reads it

The plots' reader refuses a marked plot unless its caller asks for one, so a
reader that never looked at the session's result can't measure a cut-short
analysis.

| Reader | Today, of a session that failed | Of a recorded failure |
| -- | -- | -- |
| A call's extraction | Doesn't run: the pool didn't build. | The call's error, in ngspice's words, and its type isn't asked. This is how the runner answers a call whose data it can't read today. |
| A search's advance | Doesn't run. | The call ends failed and keeps its history. Its type isn't asked, and the round's other calls go on. A plan's invocation gains that state. |
| The report | None. | The failed call's test fails with the error at its condition, as a refused extraction's does. A reduction over a group that holds it is an error, never a figure of the members that remain. |
| The verification view's curves | None. | The call's error in place of its curves, as of a plot that it can't read today. |
| An in-process caller | `SimulationError`. | The same error, raised of the record. |
| A sign-off planner, of an entry of several stages | Doesn't run. | It marks the stored entry failed, keeps its history and doesn't advance it, as the runner does a call. Today it fails its action where it can't read a stage's data. A pool's last round accepts an entry that ended failed, and still refuses one that isn't finished. |
| A sign-off pool's activity | Doesn't run. | No planner reads it: an activity is planned once and is complete as planned, and a later round skips it or is copied. Its failure is the session's record alone, which the readings and a look read. |
| A sign-off check's readings and report | Don't run. | The readings attach the failure to each condition that the stored entry stands for, where today they hold one failure for a pool's part, and the report's action fails where its check reads a failed one: a report action still fails where its check can't run. |
| A sweep's table | The failed action, from the build's events. | The variant's report, as of any test that fails. |
| A look's tables | None. | The call's status, its error and its log's tail in `calls.arrow`, and each of its plots' tables with the rows that were stored, marked in `plots.arrow`; the call has no figures. |

- **A call is failed where an analysis of a simulation that it reads is.** In a
  Monte Carlo session of several seeds, the seed whose analysis failed is failed
  and the later ones are measured, as sessions of each seed alone would give.
- **No failure becomes a successful sample.**
- **A failed session is cached**, as any result is, and isn't simulated again.
- **A sign-off check still fails its build**, at its report. What changes for it
  is that the failure is cached, its words are ngspice's, one failed entry stops
  no other entry's query, and a look has what was stored.
- **An activity that aborts before what was stored has no waveform.** Its
  transient is stored from a little before its last period, so of an earlier
  abort ngspice stored nothing. The look gives ngspice's words, which name the
  time, and the tail of the log. Seeing it means simulating it again with
  everything stored, which is no look's ([Not proposed](#not-proposed)).

### What it costs once

The session's record, the plot's mark and the request's sequence are in files
that the kernel is built of or reads, and the kernel is an input of every
solver's action. So they land in one step, which simulates every session of
every project again, once. What reads a failed call without them lands first:
the runner's and the planner's failed state, the report, the view and the
readings' path, tested on failures that a test gives them.

## A probe's path is written with a slash

A bench binds a probe today as `probes = ["DUT.tail"]`. It becomes
`probes = ["DUT/tail"]`, and a look's `v("DUT/tail")` is the same path.

- **A net's name may hold a dot and never a slash.** The circuit's rule allows
  generated names such as `R1.b` and `d[3]` (`ledare/circuit/names.rs`), and an
  instance's name is an identifier. So the walk today tries a net of the whole
  rest of the path before an instance of its first part, at each level. With a
  slash the last part is the net and the parts before it are instances.
- **The walk is otherwise what it is** (`ledare/sim/compile/probed.rs`). It
  still walks the schematic's modules, and an extracted block's cards by their
  flat node names. It still refuses a net that isn't there, and a port of an
  instance inside the block, saying to probe the net that it is connected to.
- **Sign-off's own paths follow in the same step.** Its planners generate the
  paths that a DC state's operating point probes
  (`ledare/signoff/measure/transform.rs`, `current_probes`), for the
  electromigration and the symmetry pools, and the tool that compares pools
  walks them too (`ledare/spec/gate`). The names that the metered transform
  gives a block's inner nets in an activity's testbench keep their dots: they
  are nets' names there, not paths.
- **It is what the other authored files write.** Intents, stick diagrams and
  procedural layouts name a placed block's net or device `X1/clk` and `X1/M1`.
- **A figure's key follows**: `X1/mid` of `DUT/X1/mid`, where it is `X1.mid`
  today. The operating point type's `voltages` and the input recovery type's
  `least` and `greatest` are keyed by it, and two framework tests' specs read
  `voltages["XBUF.mid"]`.
- **`DUT.inp` in a wire stays** an element's pin.
- **The dotted form has no refusal of its own**, as the format's rule for a
  renamed word has it. A dotted path holds no slash, so it gets the error that a
  probe without a path gets today, which shows the form to write.
- **What a project changes**: each probe's path in its benches, each key of two
  or more parts in its specs, and any path that a measurement type or a test
  builds itself.

The sign-off tables' `X1:mid` and `X3/X1:M1/M2` stay as they are. There the name
after the colon can be a matched group, whose members a slash joins, so the
colon marks where the path ends.

## Path mapping in the project template

Two lines of a project's `.bazelrc` key a solver session by its request alone,
so that a session that one pool simulated is answered from a disk or remote
cache for every other.
[project_template/.bazelrc](../../../project_template/.bazelrc) carried them
commented out, and sets them since step 2. Without them a pool of a look's own
simulates again every session that its block's check simulated, and so does a
sweep's variant. A query of a test or an activity doesn't need them.

The cost is what the template's comment states: the lines act on the whole
build, they change the keys of every Rust, C++ autoconf and Clippy action once,
and the solver's actions then need a sandboxed or remote spawn, so
`--spawn_strategy=local` fails them. A project that can't have that comments
them out. A project made from the template before this keeps its file, and sets
the lines itself.

## Looks and sweeps in version control

A look or a sweep that a block's README or a decision cites is worth keeping
beside the block: a figure in the README then names the target that reproduces
it. Most looks are a debugging session's and go stale; those stay in a scratch
package. Three rules make the kept ones safe.

1. **Nothing that `bazel build //...` reaches simulates or draws.** A sweep's
   tests, its entries, its pools and its reports are `manual` today. A variant's
   layout, LVS and extraction, and its qualification and sign-off tables aren't,
   and the tables hold every report in their runfiles. So a wildcard build of a
   package that holds a sweep draws each variant and runs its checks. Those
   become `manual` too. Building a sweep by its name is unchanged, as its suite
   names its entries. The decision on record rejects this, as "a sweep's reports
   build under a wildcard, as its docs promise users"; with the lead's agreement
   this proposal withdraws that promise, and [sweeps.md](../../sweeps.md) with
   it.
2. **One check isn't `manual`.** A look's is `<name>_check` above. A sweep's is
   a test of the first planning round of each variant's schematic pool, at each
   PDK that the sweep names and with its `tests`. That round builds the
   variant's parameters and netlist, needs no layout and solves nothing. It
   doesn't prove a variant's layout, its post-layout pool, or what a search
   plans later.
3. **It says what question it answers**, a look in its queries' `doc` and a
   sweep in a comment above it. Its results stay build outputs.

## PyArrow

Ledare pins `pyarrow` beside its other wheels, in `requirements.in` and the lock
for its three platforms, so that an agent has a reader that it needn't install.
The look's targets alone depend on it, as `ty`, `mdformat` and `psutil` are each
one tool's.

- **`<name>_python`** runs a script, or a line given on the command line, with
  the look's tables' directory as its argument. It depends on the tables, so one
  command builds and reads them.
- **A library** opens the tables as PyArrow tables, for a project's own Python
  targets.

PyArrow read a prototype of Ledare's plots bit for bit through its memory map
when the format was chosen ([arrow_waveforms.md](arrow_waveforms.md)). Choosing
and grouping a table's calls is PyArrow's, and what a calculator does with a
waveform is numpy's.

## A worked exploration

The trial that the steps run, on the StrongARM on gf180mcuD. Nothing of it has
been run.

1. **Read what the check judged.** A query of the test `decisions` at the
   condition whose decision time is the worst, with `v("outp")` and `v("outn")`.
   With the check built, building the look runs no solver's action, with path
   mapping or without. `figures.arrow` holds each cycle's `decision_time`, and
   the plot's table the waveforms that it was read of.
2. **Ask where it sits.** The same query with `keep_bias_point = True` and a net
   inside the block. No solver's action runs. The row has the net's voltage, and
   `devices.arrow` each device's quantities.
3. **Ask what the tail did.** A query of `bench().decisions` at that condition
   with `v("DUT/tail")`. `<name>_plan` shows a digest that the check doesn't
   plan, and the transient solves once. The type's figures are the same, to the
   bit.
4. **Change the calculation.** Add `vod := v("outp") - v("outn")`,
   `power := -v("vdd") * i("VDD")` and a window on the second period. No
   solver's action runs.
5. **Look at a failure.** A condition at which the transient aborts. The call is
   `aborted` in `calls.arrow`, the plot's table ends where ngspice stopped, and
   the block's report has its other tests.
6. **Read what sign-off simulated.** A query of an activity, with a net inside
   the block and a device's terminal's current. No solver's action runs. Then
   one of an activity made to abort before the time that it is stored from: its
   call is `aborted` with ngspice's words, and its plot has no rows.
7. **Build it remotely.** With a remote cache and
   `--remote_download_outputs=toplevel`, the tables arrive and the pools' plots
   don't.

The agent's-eye review walked one of a downstream project's real failures this
way, a converter's sampling error: the cause in three builds and one conversion
solved, where the project's agent first wrote a reader of its own.

## What it gives up

- **A look can't change an analysis, or plan one simulation of a call.** Either
  is another instance, and a look of a long search costs the search. Of the
  simulations planned, `named` chooses which are exported.
- **A column can't measure.** Whatever reads along the axis is a script on the
  table or a measurement type.
- **A look's arithmetic can drift from its type's.** The loop gain's phase is
  unwrapped along the sweep and a column's isn't; the type's figures are beside
  the table to say which was judged.
- **A failure often has no waveform to show.** An operating point that isn't
  found has none, an activity that aborts before what it stored left none, and
  one failed operating point of a merged session takes those after it. A look
  gives ngspice's words and the tail of its log, which is where finding the
  cause starts and not where it ends.
- **A terminal's current can cost the figures' equality.** Its meters change the
  circuit's matrix, and a metered transient solves on SPARSE, so a metered
  query's figures can differ from the check's and a search of it can take other
  stages; a query that only saves nets keeps them equal.
- **A query of a test or an activity shows what its pool saved and no more.**
  Should a solver's action one day write less, it shows less.
- **A target repeats what its file says of its sources.**
- **A one-off question costs a file, a target and a build.** That is small for
  an agent beside the simulation, and a viewer will write the file for a person.
- **A third kind of file** to read, check, print and document.
- **A project without path mapping pays a solve** for what its check simulated,
  in a pool of the look's own, and every project pays one there for an operating
  point that merged otherwise.
- **A recorded failure is cached.** It is the request's and the simulator's
  alone, so a build gives the same; a failure of the machine's still fails its
  action.
- **Every session simulates again once**, when the kernel learns to record a
  failure.
- **A wildcard build no longer builds a sweep's reports.**

## What the reading test found

On 2026-12-10 two agents, one Claude Opus and one GPT, that read only the public
docs, a draft of the guide as step 5 would write it, and two blocks' files,
wrote looks for eight tasks on the StrongARM and the OTA, predicted their
tables, and said what each word had first meant to them. Nothing was built, so
they were graded by reading against this proposal.

- **What they read alike, and right.** Both wrote each kind of query as meant: a
  test's at a `where`, an activity's at its use's conditions, a pool of the
  look's own for a net that the type doesn't save, the operating point that
  every simulation keeps for where a net sits, one Monte Carlo sample by
  `seeds`, and `altered` of a fixture's parameter and a type's together. Both
  said which sessions a cache answers: none that saves another net, the check's
  chunk of seeds for one sample, and every one where only columns or a window
  change.
- **The words, as the lead decided them.** Both took `trace` for one waveform;
  it is `query`. `measures`, which plans, beside `measure`, which filters, was a
  trap for both; the word that plans is `simulate`. Both read `simulations` as
  sessions; it is `named`. `analysis` is gone: a query exports every kind of
  plot that its calls' types planned ([Columns](#columns)), and the operating
  point that every simulation keeps, which is no analysis, is read with
  `keep_bias_point = True`. `look`, `where`, `conditions`, `seeds`, `altered`,
  `columns` and `window` stay: where one reader offered another name, the other
  kept the word.
- **What the draft left unclear, now stated**: what a window gives of an aborted
  plot; where an activity's stored part starts; that a pool of the look's own
  sweeps each axis of the block's own that its instance reads; and
  `v("DUT/M1.d")` beside `i("DUT/M1.d")`, a net and a terminal, as the schematic
  writes them (both the terminal since
  [names_and_terminals.md](../names_and_terminals.md), step 5).
- **What they couldn't learn before building**: a call's id, which counts its
  test's full list of conditions, and how many plots a call has. `<name>_plan`
  lists the ids and the first stage's simulations, and solves nothing
  ([The target](#the-target)); what a search adds after its first stage, as the
  StrongARM's regeneration runs another transient to refine its offset where the
  estimate isn't yet centred to its tolerance, is known only once it runs.
- **What both wanted that a look didn't give**: a device's terminal current
  during a test's transient, which is step 15
  ([A device's terminal current](#a-devices-terminal-current)): the test's
  measure runs again, metered, in a query of the look's own. Both also wanted to
  simulate a session again by hand, a noise analysis's spectra and an unwrapped
  phase, which stay out ([Not proposed](#not-proposed), [Columns](#columns)).
- **Two contradictions with today's guides**, which the steps that change the
  behaviour resolve: a failure's status (11, 12) and the template's path mapping
  (2).

## Where the code stands

Read on main at fd824c4d6, partly through the reviews' citations. Nothing was
run.

- **The format** (`ledare/spec/format`) reads two kinds of file, a bench and a
  spec, into one model (`format.proto`), in which a test has conditions,
  measures, derived values, expectations and `after_layout`. `structure.rs`
  refuses a test whose `expect` is empty. A spec's tests, and its DC states and
  activities together, are dicts keyed by name; one file names another's entry
  in one place, `bench().<name>`. Expressions are the quantities' crate's
  (`ledare/quantity/evaluator.rs`), which evaluates one real value a condition;
  a column's evaluator, over rows and complex values, is new.
- **The runner** (`ledare/spec/runner`) reads the bench's and the spec's text
  itself and checks them (`load.rs`). `plan.rs` resolves each test's full list
  of conditions, applies a population and an instance's `at` to each, and plans
  a call for each test, condition, measure and sample, its id
  `<test>/<index>/<measure>/<sample>`, the index a condition's place in the full
  list. Before that it reads a test's `after_layout`, whether its expectations
  read the layout, its reductions' groups of conditions and its limits' units; a
  test with no expectations passes each. A plan holds ids and histories
  (`preparation.proto`), and a stage's simulations hold what each simulated at;
  neither holds a test's own condition. The one filter is `--test`, which a
  sweep's `tests` sets.
- **The macros** (`ledare/ledare.bzl`): `ledare_block`, `ledare_variant` and
  `ledare_sweep` are symbolic macros defined there, the last loaded through
  `ledare/sweep/sweep.bzl`. A target of one is visible to what it states and to
  the package that defines the macro, which is how a sweep or a variant names a
  block's private targets by labels that it derives; the proposal that made them
  symbolic recorded Bazel doing so.
- **A block's pools**: the spec's, `<block>_<pdk>_simulations` and
  `..._postlayout_simulations`, the second of a block with a layout, and
  sign-off's, `..._electromigration_simulations`, `..._hot_carriers_simulations`
  and `..._symmetry_simulations`, each `manual`. Every one gives its last
  round's plan, each stage's simulations and index, and its results' directories
  (`SimulationsInfo`, `ledare/spec/simulation.bzl`); a spec's also gives
  `extracted.binpb` (`RunnerPoolInfo`). The block's own provider carries none of
  them. A pool's rounds and the sign-off pools are private to their package.
- **A pool's rounds**: a planning round and a results target for each stage,
  counted when BUILD files load. A round whose previous plan has every
  invocation complete is copied, and runs no planner. The solver's template
  declares each session's `session.binpb` and each of its plots from the markers
  that the compile program writes of the request's outputs.
- **A session's identity** (`ledare/toolbox/ngspice/compile`): each simulation
  is lowered alone and keyed by its own request. Those of one stage that share a
  deck's prefix merge, operating points and AC analyses alone (`deck.rs`,
  `merge/lib.rs`). A Monte Carlo session's seeds are its PDK's chunk
  (`adapt.rs`). Probes are among a deck's saved vectors.
- **Probes through the runner**: a type's `Simulation.probes` are copied into
  the stage's simulations, compiled into the index's bindings in their order,
  and given back to the type's program as that list (`stages.rs`, `rounds.rs`).
  Nothing holds a plot to the vectors that its type asked for.
- **Extraction**: `spec_runner collect` writes `extracted.binpb`, a `Responses`
  of each call's result or error by its id
  (`ledare/spec/measurements/protocol.proto`).
- **The capture**: every deck, an activity's too, keeps an operating point after
  its analyses, a plot of one point. It holds the deck's ordinary saves and the
  inner nets that the deck saves for it (`deck.rs`, `inner_nets`): not a path
  too long for ngspice, and of an extracted block the annotated schematic nets
  that resolve to a node. The stage's index binds the schematic's nets to its
  vectors, and names the capture's and the devices' files of each simulation.
  The session's result holds the listing, a quantity's name and value for each
  device's card, and whether the point was solved (`result.proto`).
- **The electromigration pool** (`ledare/toolbox/signoff/pools`,
  `ledare/signoff/measure`) simulates the schematic-level circuit that the
  layout's action gives, or the schematic's of a block without one, never the
  extracted netlist. It plans each DC state and each activity at each condition
  of the use, which is the requirements' lifetime. Its plan holds stored
  entries, `bench/<k>`, one for the conditions that differ only in a passive
  corner that changes nothing; which conditions a stored entry stands for is in
  no output of the pool, and the readings' program rebuilds it, and the meters'
  numbers, with the planner's code and the testbench as it was. An activity's
  transient is of the block drawn flat into its testbench (`transform.rs`): the
  nets that its devices connect are the testbench's, and a source of 0 V meters
  each device's terminal. It is planned once, complete as planned, and stored
  from its last period's start (`em_plan.rs`). A DC state is two stages, and the
  planner reads its first stage's data before it advances, failing its action
  where it can't (`prepared.rs`).
- **A sweep's variant** (`_sweep_variant`) is how another package builds a
  block's pools: it takes the block, its measurement types and a stated
  `simulation_stages`, is `testonly`, and passes no child forms.
- **The plots** (`ledare/sim/waveforms`): the crates `waveforms_write` and
  `waveforms_read` write and read a plot, the reader through a memory map. Its
  `column_from` and `values` read rows from one onward and chosen rows, for the
  sign-off readings alone (`ledare/signoff/plots.rs`).
- **The kernel** (`ledare/toolbox/ngspice/solver/lib.rs`) decides after ngspice
  exits. The bundled ngspice states each analysis's start and its outcome on its
  error stream (`third_party/ngspice/analysis_status.patch`), a start alone on
  some early returns, and each raw file that it opens; the capture's `op` goes
  to its own log, and its write and its listing don't. `incomplete` reads them
  and places a failure between the plots written before and after it; then the
  kernel takes ngspice's exit, `reported_error`, and each missing raw plot for a
  failure. A request lists its outputs' files and no sequence of analyses
  (`request.proto`). ngspice's raw files, the cut-short one among them, are in
  the kernel's scratch directory, which is removed. Plots are converted only
  after the checks pass. `Header::plot` refuses a plot of no points. The kernel
  publishes no file of no bytes; readers take one for no plot, from before.
  `SessionResult` (`ledare/sim/session.proto`) has no field for a status or an
  error, and the kernel is built of it.
- **A call's error exists already, in extraction alone.** Where the runner can't
  read a session's data it records the call's refusal without asking its type
  (`rounds.rs`), the report records the first at each condition as a `TestError`
  (`spec_report.proto`), and the verification view shows it. In a search's
  advance the same fails the round. A plan's invocation has no state for one
  that ended in an error.
- **Probes**: nine bindings in five benches, the resistor preamplifier's, the
  double tail's `precharged` and three framework tests'. The checker splits at
  the first dot (`check.rs`), the walk is `ledare/sim/compile/probed.rs`, and
  `ProbedNet.name` gives the figure's key (`measurement_type.py`). Sign-off
  generates dotted paths of its own (`transform.rs`), and the pool gate has a
  walker of its own (`ledare/spec/gate/held.rs`).
- **Wheels**: `requirements.in` and `requirements_lock.txt`, for Linux x86-64
  and both macOS architectures, with numpy at 1.26.4 and no pyarrow.

## How the code is laid out

Each piece goes where the code that it extends is, in files of its own beside
the large ones (`check.rs`, `ledare.bzl`), and nothing is written twice. A look
is a dialect of a spec, so what is its own is under `ledare/spec/`, beside the
format and the runner, and one file of it is in `ledare/`: the macro's.

| Piece | Where |
| -- | -- |
| The file: its model, reader, checker and printer | `ledare/spec/format`: `format.proto` and modules of its own |
| A look loaded with its bench and spec; a `where` resolved | `ledare/spec/runner` (`load.rs`, `conditions.rs`) |
| A query of the look's own planned | `ledare/spec/runner` (`plan.rs`, `spec_runner plan`) and the spec pool's rule (`ledare/spec/simulation.bzl`) |
| The check, the tables and the plan's listing | `ledare/spec/look`: a crate and one program |
| A table of strings, numbers and nulls | `ledare/sim/waveforms`: a third crate |
| The macro | A file of package `//ledare`, loaded through `ledare/spec/look/look.bzl` |
| A column's evaluator | `ledare/quantity`, beside a formula's |

- **A look's words are refused in a spec and a bench as any word is that a
  file's kind lacks.** The reader binds each call's keywords against its
  message's fields, and each place in a file names the calls that it takes, so a
  look's words are lists of its own, in code of its own. The one list that the
  three kinds of file share is an expression's functions (`FUNCTIONS`,
  `ledare/quantity/evaluator.rs`), and it stays as it is. `v`, `i`, `phase`,
  `real` and `imag` are admitted by a mode of an expression's conversion that a
  look's columns and formulas alone set, in its conversion of calls and in
  `holds_own`, as a statistic is admitted by one that a spec's tests' own
  expressions alone set (`ledare/spec/format/expression.rs`). There `v` and `i`
  take a string and name a vector; they aren't functions. The reader's tests
  hold each of a look's words refused in a spec and in a bench.
- **A query of the look's own is planned as a test, once the look is checked as
  a look.** `spec_runner plan`, given a look, reads and checks it as it reads
  and checks a spec. The format's check of a look types, of each query, the
  bench's expressions that its measures reach, through their instances and
  fixtures, those that `altered(...)` keeps among them, and holds that the
  query's conditions sweep each axis that they read. It types no other
  expression of the bench. A spec's check types the whole bench at the axes that
  its tests sweep together, which a look can't: a query of the StrongARM's
  `bench().offset` at the nominal condition sweeps no `common_mode`, and the
  bench's `decided_common_mode`, which reads `condition()["common_mode"]`, isn't
  among what it reaches (`check_bench` has no swept axes at all). It then lowers
  each query with `simulate` to a test with no expectations, and `altered(...)`
  and an instance written whole to instances of a bench held in memory, and
  plans them by the planner's code (`plan`, `plan.rs`). Of a test, that code
  reads its name, its conditions, its measures and its `after_layout`, and of a
  measure its instance, found in the bench by name; a test with no expectations
  passes each check that it makes before it plans. The lowered tests are never
  read or checked as a spec's, so the reader's and the structure check's refusal
  of a test with no expectations stays a spec's. The lowered spec's formulas are
  the look's of values and of conditions, and none of its columns', as
  `Formulas::of` converts every formula as a spec's.
- **The look's own pool is the spec pool's rule given a look**, with the same
  rounds, so its outputs are a check's pool's (`SimulationsInfo`,
  `RunnerPoolInfo`), and the tables' action reads it as it reads a spec's pool.
  What the rule takes of the block for a check it takes of the look instead. Its
  stages are the look's `simulation_stages`, where a check's pool is held to its
  block's schedule (`_runner_round`). It plans the look's queries, with none of
  a check's `tests` and `unsimulated`. A variant's child forms reach it through
  the variant's block-under-test files (`<name>_block_under_test_files`), whose
  label the macro derives.
- **The rounds after planning take the look's calls as they are.** `advance`,
  `gather`, `extract` and `collect` read neither file, and the lowered calls are
  requests and compile inputs as a check's are, each id unique, so they run
  unchanged for step 8. A look's saves (9) travel through `gather`, which makes
  a stage's simulations of the compile inputs.
- **The look's program** (`ledare/spec/look`) has three commands, `check`,
  `tables` and `plan`, on one loading of the files. It is apart from
  `spec_runner`, which every spec pool's planning runs, so an edit of it runs no
  pool again. A query's kind chooses its calls; then one walk of each call's
  stages to its plots (`spec_decode`'s `stages.rs`, which the view's curves walk
  too), one application of its columns and its window, and one set of writers
  serve every kind. The check runs the same choice of calls, up to what it would
  read of a pool. `stages.rs`'s `plots` stops at a call's first plot that is
  missing or empty, so a walk that records each analysis's outcome and goes on
  comes with the statuses (11).
- **What the verification view already computes, the look reads from the same
  code.** A listed device's schematic name is the view's join
  (`ledare/view/spec/op.rs`, `Join`), which moves below the view as it is. A
  call's result is decoded by the runner's `decode_result`
  (`ledare/spec/runner/figures.rs`), which the view calls too, into a checked
  message. The view's walk of that message (`results.rs`, `flatten`) skips unset
  fields and writes text, and the runner's validation walks the descriptor
  without giving the fields, so what is new is a walk that gives them: each
  field's path as a spec writes it, its kind, its value, and whether it is set.
  The view keeps its own formatting over it. Each piece moves to a crate that
  the view and the look both read, in the step that first needs it (4 and 6),
  and the view reads it there in the same change.
- **The macro is defined in package `//ledare`**, in a file beside `ledare.bzl`,
  as Bazel checks a symbolic macro's targets' references from the package that
  defines the macro ([The target](#the-target)), and a block's private pools are
  visible to its own package and to `//ledare` alone.
  `ledare/spec/look/look.bzl` loads it for other packages, as
  `ledare/sweep/sweep.bzl` loads a sweep's. The names of a block's targets that
  the look derives are made by functions of one file, which `ledare.bzl` calls
  where it declares those targets too.
- **A column's evaluator is a second walk of a checked expression.** The checker
  that types a formula types a column (`ledare/quantity/evaluator.rs`), with
  whether a value is complex carried in its checked tree. One dispatch of each
  function serves the walk of one value and the walk of rows and complex values.
  `abs` of a complex value is its magnitude. `sqrt`, which the checker lowers to
  a power, refuses a complex value before it does.
- **The tables' writer is a crate of the plots' package**, beside
  `waveforms_write` and `waveforms_read`, and a query's plots are written by
  `waveforms_write`. `ledare/tables` is another thing, sign-off's rendered
  tables.

## Steps

Each lands as a change of its own with the docs and the decisions that it
touches, and every test passes after each. No project uses a look before the
last of them, so the order is the implementation's: what reads a pool that
exists comes before what plans one. Steps 3 to 5 are the first that are of use
alone: they read every completed check's figures and waveforms.

00. **A reading test**, as the spec reductions' was: agents write looks from a
    draft of the guide and say what tables they expect. Run on 2026-12-10
    ([what it found](#what-the-reading-test-found)).
01. **A probe's path with a slash.** The checker, the walk, the figure's key,
    the Python type API, the five benches, the two specs and the tests;
    sign-off's generated paths and the pool gate's walker.
02. **Path mapping in the project template**, with what the guide says of a
    local spawn strategy.
03. **The file and its check.** The format's third root with its three kinds of
    query, its checker and printer, and the reader's tests of a look's words in
    a spec and a bench; the look's program with its `check`; `ledare_look`,
    defined in package `//ledare`, with an analysis test of a look in another
    package reaching a block's private pools, its stated sources and
    `<name>_check`, of a test's query and its `where`, by the runner's
    resolution of a test's conditions from the bench, the spec and the PDK's.
04. **A test's tables.** A third crate of the plots' package for a table of
    strings and numbers; a walk of a result's fields by its descriptor, in a
    crate that the view reads too; the action over the block's spec pool, with
    the same resolution of a test's conditions; bare terms, the plots of every
    kind of analysis, keyed by their role, a noise analysis's listed with no
    file, a query without columns, the window, `measure`, `where` and `seeds`;
    `<name>`, and `<name>_plan` of a test's query's calls. Leg 1 of the trial.
05. **PyArrow and the guide.** The pinned wheel and its two targets; a guide,
    `docs/looks.md`, its row in the reading map, and the macro in the public
    Bazel surface's list. Leg 7 against a remote cache.
06. **The bias point's tables.** `keep_bias_point = True`; a term found by the
    index's bindings, and one that the capture lacks refused; `devices.arrow`,
    with a device's schematic name after layout, by the view's join moved to a
    crate that both read. Leg 2.
07. **An activity's tables.** The electromigration pool's entries' conditions
    and each path's vector as outputs of its first round, carried by each round
    after; a row for each condition and a file for each stored entry; the check
    of an activity's query. The first half of leg 6.
08. **A pool of the look's own.** `spec_runner plan` given a look: the look's
    check, then each query with `simulate` lowered to a test with no
    expectations and planned by the planner's code. The spec pool's rule given a
    look, with the look's stages and none of a check's filters, and with what
    its block's check's takes, child forms among them through the variant's
    block-under-test files. The first planning round in `<name>_check` where it
    draws no layout, and `<name>_plan`.
09. **A look's own saves and instances.** The list of a look's saves in the
    compile contract, through `gather`, the deck and the index, with the tests
    that an empty list changes no request and that a type's figures are the same
    with a save as without, and that a capture's term adds none; a node of an
    extracted netlist alone; `altered(...)`, of an instance's parameters and its
    fixture's, and a measure written whole. Leg 3.
10. **A type's names for its simulations**, in the measurement API, the stage's
    simulations and `plots.arrow`, with the test that a name changes no request;
    and a query's `named`.
11. **A failed call's readers.** A plan's invocation that ended failed, in the
    runner and in sign-off's planner, and a last round that accepts one; a
    search's advance and a call's extraction of one; the report and the view;
    the readings' failure of each condition and the report's; the statuses in
    the look's tables, by a walk of a call's plots that records each analysis's
    outcome and goes on. Tested on failures that a test gives each reader. No
    file that the kernel is built of changes, so no session simulates again.
12. **A failure's record.** The sequence of a deck's analyses in its request,
    and the statement that ends each one's output commands; the record in a
    session's result, by its analyses' plots, and the mark in a plot, written
    and read, with the block's and the PDK's keys in a look's plot files; the
    kernel binding ngspice's statements to the sequence, recording an analysis
    that ngspice aborted of a failure of the solve at its condition, by the
    error that ngspice states (E_SINGULAR, E_ITERLIM, E_TIMESTEP), taking its
    words and its exit for its own, and exiting 0, and failing an abort of any
    other error in ngspice's words, its own line first; an operating point that
    isn't found, of a merged session after layout; the in-process error; the
    solve contract and the plot's rule. Tests of a last or only abort, an abort
    that writes no plot, a noise analysis whose operating point fails, a `write`
    that gives another plot than its analysis's, a `write` that fails within an
    abort's bounds and a capture's error just outside them, each still the
    action's failure, a merged request of several seeds with a failed seed
    between two that complete, a later member's and a capture's `failed after`
    found through the index, an activity that aborts before what it stored, and
    a BSIM4 device's setup error and a save that the circuit hasn't, each the
    action's failure. Leg 5 and the second half of leg 6. Every session
    simulates again once.
13. **Expressions.** A column's evaluator over rows and complex values; formulas
    and labels; `phase`, `real` and `imag`. Leg 4.
14. **Looks and sweeps checked in.** A variant's layout targets and tables
    `manual` in a sweep, a sweep's check that isn't, and the guides' advice.
15. **A device's terminal current in a pool of the look's own, by meters**
    ([A device's terminal current](#a-devices-terminal-current)). The compile
    contract's list of terminals beside its saves, which hold nets alone,
    through `gather` into every stage; the deck compiler's meters in the
    testbench and their binding, before layout and, of a MOSFET, after it; and
    SPARSE for a metered transient. Its tests: a MOSFET's, a PDK resistor's and
    a PDK capacitor's terminals' currents sum to zero before layout in a
    transient, an AC and a DC analysis on each PDK, and so do a net's that joins
    meters alone; an extracted MOSFET whose fingers have their drain and source
    swapped sums them in the right sign, the drain of one whose drain and source
    share a net is refused, and so is a passive after layout; a metered Monte
    Carlo sample has the check's draws; a meter is bound in a search's later
    stage; an empty list changes no request; representative numeric figures of a
    metered query agree with the check's to stated tolerances, and a net's save
    keeps them equal; a meter of a break's simulation, or in a query of the
    look's own of the bias point, is refused; and the resistor preamp's
    `recovery` measure, metered at `DUT/M0.d`, keeps the figures that read
    `DUT/tail` to their tolerances. Its documentation: the public guide's term
    in a query that simulates, its caching and what isn't available yet; the
    compile contract's comments; and the decisions on a look's saves and a
    break's walk, which the meters share. Built on 2026-12-11. Its
    qualification: the before-layout terminals' and the drain net's currents
    summed to within 1.4e-16 A of currents up to 7.6e-4 A in a transient, an AC
    and a DC analysis on both PDKs; the extracted inverter's swapped NMOS's
    drain, at one finger's drain and the other's source, drew 2.1658e-5 A of the
    supply's 2.1658e-5 A on sky130A and 9.2368e-5 A of 9.2368e-5 A on gf180mcuD;
    a NAND's delays moved by 2.1 fs and 0.25 fs of 104 and 116 ps, within the
    stated 0.1 ps, and the resistor preamp's `recovery` figures, metered at
    `DUT/M0.d`, by under 2e-14 V of the tail's and 1.1 µV at most, within 0.1
    mV, after layout by 2.1e-11 V; and the preamp's extracted `recovery`
    transient, metered at M0's 16 fingers, took 2.13 s on SPARSE against 1.72 s
    unmetered on KLU. Where each is recorded:
    decisions/netlists_and_simulation.md, "A look's meter of a device's terminal
    is a 0 V source ...", and decisions/specs.md, "A look's query that simulates
    meters each device's terminal ...".

Steps 1, 2 and 14 don't need a look and can land at any time. Step 15 follows 9,
whose saves it extends; it is numbered last as the reading test added it. Steps
10, 11 and 12 each add a column to the look's tables beside what they change
elsewhere, so they keep their place, 11 before 12.

## What it changes of the decisions

Each by its first words.

In [decisions/specs.md](../../internal/decisions/specs.md):

- "A type's roles are the fields of its parameters message whose types are ...":
  a probe's path with a slash and its figure's key (1).
- "The format grows by additions, ...": followed, a renamed form having no
  refusal of its own (1).
- "The model of a bench file and a spec file is format.proto's messages, ...": a
  look's file is a third, and `altered(...)` a measure of it (3, 9).
- "A spec check's extractions, a search's advances and a spec view's show calls
  name each analysis's plot ...": the look's tables are one more reader (4), and
  they alone read a marked plot (12).
- "Every session's result reaches a search's advance or an extraction after
  ...": a session that failed no longer fails an advance's round; its call ends
  failed (11). A result that the filesystem fails to give still fails the
  action.
- "A block's test or script that measures beyond its spec runs its bench's ...":
  a look is how a waveform is read in Bazel; `data_run` stays for a script that
  measures (4).
- "Sweeps run the block's own spec, through layout, as Bazel targets: ...":
  nothing that a wildcard reaches simulates or draws, with a check that isn't
  `manual` (14).
- New entries: a look's file and its three kinds of query; the rule that admits
  a word to a column, and a complex value's words; the tables and their keys; a
  look's saves beside a type's probes (9), and its meters of a device's
  terminals beside them (15); a type's names for its simulations.

In [decisions/blocks.md](../../internal/decisions/blocks.md):

- "`ledare_block` and `ledare_variant` are Bazel symbolic macros, ...":
  followed. `ledare_look` is defined in their package, so the labels that it
  derives are checked from there (3).
- "A sweep's targets are `testonly`, which Bazel refuses to every target that
  ...": its rejection of tagging every sweep's layout targets `manual` is
  reversed, and with it what the docs promise of a wildcard build (14).

In
[decisions/netlists_and_simulation.md](../../internal/decisions/netlists_and_simulation.md):

- "Probes walk the circuit.": the path's separator, and a node of the extracted
  netlist alone in a postlayout look (1, 9).
- "A simulated series is an Arrow IPC file, which the crates `waveforms_write`
  and `waveforms_read` ...": a third crate of that package names Arrow types,
  for the look's tables, and the look's Python targets name PyArrow (4, 5). A
  plot's mark is the two crates' (12).
- "A solver session is keyed by its request: every pool's stage's sessions are
  ...": the two lines are the template's default, and a project's to remove (2).
- "A planning round whose previous plan has every invocation complete is copied
  ...": an invocation that ended failed is complete (11), and a copied round
  carries what the first round published of its entries (7).
- "A pool's stages are declared by the number that its block or its variant
  states: ...": a look's own pool's are the number that the look's target
  states, `simulation_stages`, and not its block's (8).
- "In-process callers drive a PDK's two programs through a driver in Rust, ...":
  the driver raises a recorded failure as it raises a failed solve (12).

In [decisions/signoff.md](../../internal/decisions/signoff.md):

- "A report action fails where its check can't run; ...": kept, and it is the
  report's action that fails. A planner marks a failed entry and goes on (11).
- "A sign-off pool of a check of a layout plans, simulates and reads one stored
  entry ...": the pool publishes which conditions each stored entry stands for,
  and each path's vector (7).

In [decisions/pdks_and_tools.md](../../internal/decisions/pdks_and_tools.md):

- "Ledare's non-test code names no PDK or PDK package, ...": followed. The look
  reads what a pool publishes and names no planner (7).

In [the ngspice simulator's](../../../ledare/toolbox/ngspice/docs/decisions.md):

- "Every simulation keeps an operating point once a request and seed, after the
  ...": a look's tables read it, by the index's bindings (6), and one that
  follows an aborted analysis in its reading is marked (12).
- "A session fails where ngspice didn't complete an analysis, or interrupted
  one, ...": an analysis that aborts is recorded, by its place in its request's
  sequence, and one interrupted or resumed still fails its action (12).
- "A PDK's solve program solves one session's request into the directory that
  its caller gives, ...": a solve program may record a simulator's failure as
  its session's result, and exit 0 (12).
- "A session's plot is its request's table exactly, in both directions.": of a
  marked plot too, with fewer rows or none (12).

[simulations.md](../../simulations.md#bazel-ownership-and-caching) says "Failed
or missing analyses fail their action; no error becomes a successful sample".
Its second half stays (12).

## What stays open

- **The citations of this proposal at its old path**, proposals/looks.md: seven,
  in the sources of the ngspice simulator's kernel, which every solver action's
  key holds through the kernel that they build, so that an edit of a doc comment
  in one of them can change the kernel and simulate every session again. Each is
  rewritten with the next change that edits it:
  - ledare/sim/session.proto;
  - ledare/sim/waveforms/write.rs;
  - ledare/toolbox/ngspice/request.proto;
  - ledare/toolbox/ngspice/solver/record.rs, record_tests.rs and tests.rs;
  - ledare/toolbox/ngspice/words/lines.rs.

## Open questions

1. **Which of ngspice's other errors are a circuit's.** An analysis that it
   states aborted of a singular matrix, an iteration limit or a time step too
   small is, an operating point that isn't found among them (step 12); an abort
   of another error, as a model parameter that a device's setup refuses or a
   save that the circuit hasn't, isn't. What `not-started` is said of, what a
   start with no outcome means, and whether any other error of `doAnalyses` is
   ever the circuit's, weren't read. Each is recorded once a test shows what
   ngspice does, and fails its action until then.
2. **Whether a project that builds no look fetches PyArrow's wheel.** It
   doesn't, so PyArrow is in Ledare's one lock (answered by step 5). The pip
   hub, `@pypi`, is a repository of aliases, and each wheel is a repository of
   its own that Bazel fetches only when a target that it builds depends on it;
   the extension reads PyPI's index of each locked package when it is evaluated,
   which is metadata and not a wheel. On macOS ARM64 with `pyarrow==25.0.1`
   pinned, and PyArrow's wheel repository and its entry in the repository cache
   removed, a build of targets that use numpy, SciPy, KLayout and protobuf
   fetched those wheels and not PyArrow's: its repository wasn't materialized
   and its wheel's SHA-256 wasn't in the repository cache. A build of a target
   that depends on PyArrow then fetched both, a 35.9 MB wheel. The pin is 25.0.1
   and not 26, which refuses to import below numpy 2, where Ledare keeps 1.26.

## Not proposed

- **Simulating one session again by hand**: with everything stored, to see an
  activity that aborted before its last period; with another tolerance, method
  or solver; or with parasitics taken out. It is what finding the cause of an
  abort most often needs, and the agent's-eye review's first gap. A better
  simulator removes most of the need and not all: a tolerance is a parameter of
  any solver. A supported way to do it is a proposal of its own.
- **Reduced solver outputs**, a solver's action writing only what its
  measurement asks. A look doesn't need it, and the lead isn't sure it is
  wanted. A look states which vectors and rows it reads, so a later reduction
  would have what it needs. The smaller step for disk is to give the measurement
  API's `Tran` the stored-from time that sign-off's has.
- **Reading data out of a session that failed.** The analyses after a failed one
  in the same reading of the circuit might be sound, and nothing here tries to
  show it.
- **A window in the solver's request, or an earlier stop.** A later start
  doesn't shorten a solve, as ngspice simulates from 0 and stores from the
  start, and either would give the type's extraction another plot than its own.
- **A query of a DC state.** Its pool simulates one in two stages of operating
  points, the second of fixtures that the planner makes, and sign-off's report
  shows its values.
- **A query of the hot carriers' pool or the symmetry check's.** The first
  simulates the activities that the electromigration pool does, and what it
  alone keeps, each device's channel current, waits for a look that wants it.
- **A node of an extracted netlist by a device's terminal**, `v` of the gate of
  `MNAP1` for the piece of wire that it sits on. A postlayout look names the
  node. A terminal's current, `i`, is step 15's, which meters the extracted
  cards' pins. Built since by
  [names_and_terminals.md](../names_and_terminals.md), step 5:
  `v("DUT/MNAP1.g")` reads the voltage at the gate, the mean of its fingers'
  nodes after layout.
- **A look in the spec's file.** A spec is an input of planning, reports and the
  datasheet, and a look must be writable where a spec isn't: in a scratch
  package, in another module, or of a sweep's variant.
- **A look as BUILD attributes alone**, which would do for naming a call and not
  for conditions' algebra, formulas or columns.
- **A command line or an in-process path.** Neither is a declared output, so
  neither works with a remote executor.
- **SQL, DuckDB, Polars or DataFusion.** PyArrow reads the tables, and each of
  the others can be added when a look needs it.
- **A viewer.** Ledare's own or another's, later, on the same tables.
- **Words for decibels**, which #395 decides.
- **A noise analysis's spectra as tables**, which need terms of their own.
- **A fixture with no measurement type**, a raw analysis as a library type with
  an empty result.
- **One spelling for a placed block's net across authored files and sign-off
  tables.** The colon does a job there
  ([above](#a-probes-path-is-written-with-a-slash)).
- **A switch for the removal of stale results**, which a remote executor wants.
  It belongs with remote execution.
- **A database of runs.** A look's tables are a build's outputs.
