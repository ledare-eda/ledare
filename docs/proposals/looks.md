<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: looks, a block's waveforms as tables

Status: proposed on 2026-12-10, from a design discussion with the lead, with its
[steps](#steps). Nothing is built. Revised twice the same day after two reviews,
one of the design and one from the seat of an agent building blocks.

Ledare says whether a block meets its spec. It has no good answer to "what did
this node do". The spec reductions proposal stated the problem and left it to a
proposal of its own
([Down to the waveform](done/spec_reductions.md#down-to-the-waveform)); this is
that proposal.

It adds a **look**: a file in the spec's format that says which simulations to
read and which columns of their waveforms. Bazel builds it and writes Arrow
tables. A look reads from one of two places:

- **what the block already simulates**, a test of its spec or a DC state or an
  activity of its sign-off, out of the block's own pools, solving nothing;
- **a pool of its own**, for a question that the spec doesn't ask: other
  conditions, another instance of a measurement, or a net that no type saves.

Four smaller changes come with it:

1. **A failed simulation becomes its call's status**, in every pool. A check
   then has a report where one analysis aborts, and a look shows the plot that
   ngspice left.
2. **A probe's path is written with a slash**, `DUT/tail`, in a bench as in a
   look.
3. **Path mapping is on in the project template**, so that a look's own pool can
   share sessions with a check ([which ones](#what-a-look-simulates)).
4. **Looks and sweeps may be checked in**, with every target that simulates
   tagged `manual` and one cheap check that isn't.

It is for agents first. A viewer comes later and separately, and would open the
same tables. It doesn't reduce what a solver's action writes, the other problem
of that section ([Not proposed](#not-proposed)).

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
  ([simulations.md](../simulations.md#what-every-simulation-keeps-of-its-operating-point))
  and gives nothing that reads them. A downstream project's agents filed that as
  a bug and wrote a reader of a check's extraction files. It also stops working
  with a remote executor: Bazel then downloads only the outputs that a build
  asks for by name (`--remote_download_outputs=toplevel`, its default), and a
  pool's plots are intermediate.
- **A net inside the block is in no plot of a spec's** unless a measurement type
  saves it as a probe. Otherwise it is in the operating point's capture alone,
  at one point.
- **A simulation that fails leaves nothing.** The solve program writes a
  session's directory whole or not at all, and Bazel keeps no output of a failed
  action. So a transient that aborts can't be looked at, and its pool's check
  has no report. Bazel caches no failed action, so every build simulates it
  again up to where it fails.

## A look

### The file

A look of the StrongARM, `decisions.look`, with a trace of each kind:

```python
period = r().clock_period
slow = corners("ss") * temperatures(125)

look(
    traces = {
        "slow_decision": trace(
            test = "decisions",
            conditions = slow,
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
        "heaviest_activity": trace(
            hook = "positive_at_0_8_of_supply",
            conditions = corners("ff"),
            columns = [v("outp"), v("DUT/tail"), i("DUT/M1.d")],
            doc = "What sign-off simulated of the activity that draws the most.",
        ),
        "tail": trace(
            measures = [bench().decisions],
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
  ([bench_format.md](../bench_format.md)). The crate that reads a bench and a
  spec reads a look as a third kind of file.
- **A trace states one source**, `test`, `hook` or `measures`, then `columns`,
  and optionally `window`, `analysis`, `samples` and `doc`.
- **Nothing reads a look.** No spec, no bench and no measurement type does, so a
  look can't change a verdict. A spec still refuses a test with no expectations.

### A trace of what the block simulates

`test = "decisions"` names a test of the block's spec, as the spec's `tests`
keys it. `hook = "positive_at_0_8_of_supply"` names a DC state or an activity,
which are one namespace there. Either reads a pool that the block builds for its
own checks. It plans nothing and solves nothing of its own.

- **`conditions` chooses, and plans nothing.** A call is exported where its
  condition agrees with one of the trace's on every axis that the trace names. A
  trace that names no condition exports every call. One of the trace's
  conditions that matches no call is an error, so a look can't come back empty
  by a misspelling.
- **A test's trace reads the spec's pool**, the schematic's, or the extracted
  netlist's where the target says `postlayout = True`. Its calls are the
  check's, with the check's ids. `measure = "cycles"` keeps one of the test's
  measures, by its label; without it each is exported.
- **A hook's trace reads a sign-off pool.** The electromigration pool simulates
  DC states and activities, and a trace reads it unless it says
  `pool = "hot_carriers"`, which simulates activities alone. Its conditions are
  the use's: MOSFET corner, passive corner and supply, at the lifetime's one
  temperature. Conditions that differ only in their passive corner may share one
  stored simulation, which the trace's tables say.
- **It reads only what the pool saved.** Of a test, the fixture's nets and
  sources and the type's probes. Of an activity, the block is drawn flat into
  its testbench, so every net inside it is saved, and each device's terminals'
  currents are metered: `v("DUT/X1/mid")` and `i("DUT/M1.d")` need no save. A
  term that the pool didn't save is refused by the check, with what would give
  it: a trace of `measures`.
- **Its sessions are the check's own**, merged operating points among them,
  whatever a project's `.bazelrc` says. Building it builds the block's pool,
  which a build of the check already did.
- **A pool that the PDK doesn't list is empty**, and a hook's trace of it is
  refused.

### A trace of the look's own

`measures = [...]` plans calls in a pool of the look's own, as a test does. It
is for what the block's pools don't hold.

- **A measure is an instance of the bench**, `bench().decisions`, named by its
  name there, or `monte_carlo(bench().offset, samples = 30)` as a spec writes
  it.

- **Or an instance written in place**, of a type that the block's verification
  names and a fixture of the bench, with a label, as a bench writes one. It is
  how a look changes a stimulus or runs less than the bench's instance does:

  ```python
  measures = [
      one := comparator_cycles(
          testbench(bench().clocked, difference = q("0 V"), ...),
          differences = [r().smallest_input],
          ...
      ),
  ],
  ```

- **`conditions` are planned**, written as a test's are; a trace without them
  runs at the nominal condition.

- **It reads the bench and not the spec.**

In either kind of trace, `samples = [17]` filters each population by its
samples' numbers. Sample *k* is seed *k*, as in a check. In a trace of the
look's own each kept sample is planned whole: its session, which is its PDK's
chunk of seeds, and its search's every stage.

### Columns

A column is an expression over the vectors of one plot, evaluated row by row.

- **Terms name a vector.** `v("outp")` is a net's voltage and `i("VDD")` is a
  voltage source's current, each of the fixture by its name. `v("DUT/tail")` is
  a net inside the block under test, by its path
  ([below](#a-probes-path-is-written-with-a-slash)). In a hook's trace
  `i("DUT/M1.d")` is the current into a device's terminal, the device by its
  path and the terminal as a pin is written.
- **A term is the plot's vector as ngspice saved it.** A source's current is the
  current into its positive terminal, so a supply's is negative while it sources
  ([simulations.md](../simulations.md#what-every-simulation-keeps-of-its-operating-point)).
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
  last three are new. `min`, `max`, `exp`, `ln`, `log10` and `sqrt` refuse a
  complex value. A complex column is written as its two parts.
- **An expression has a name where it is computed.** A formula at the top of the
  file names one that isn't exported, `t = v("out") / v("inp")`. A label in
  `columns` names one that is, `loop := t / (1 - t)`. A column may read a
  formula or a column before it. A bare term needs no label and is named by its
  vector. Two columns of one name are refused.
- **A trace exports the plots of one kind of analysis.** Where its calls'
  simulations run more than one kind, it says which, `analysis = "tran"`.
  `"ac"`, `"dc"` and `"op"` are the others.

Computed columns are the last of a look to be built ([steps](#steps)). An agent
that analyses a waveform needs numpy anyway and can export bare terms. A column
earns its place where no script reads the table: a person, a viewer, a
checked-in look whose figure is a derived quantity, and a smaller download from
a remote executor.

### The window

`window = (start, stop)` limits the exported rows to a range of the axis, in the
axis's unit: the second clock period above. It is of a transient's time or an AC
analysis's frequency, which only rise; a trace of a DC sweep or an operating
point has none. The rows are the solver's own, from the last at or before
`start` to the first at or after `stop`, so that a reader can interpolate at
either end. Without it every row is exported. An activity's transient is stored
from just before its period, so its plot starts there.

It is applied when the table is written and changes no simulation
([Not proposed](#not-proposed)).

### The target

```starlark
load("@ledare//ledare/look:look.bzl", "ledare_look")

ledare_look(
    name = "decisions",
    src = "decisions.look",
    block = "//blocks/strongarm",
    pdk = "gf180mcuD",
    simulation_stages = 4,
)
```

The file says what to read. The target says of what: `block` is a block, a
variant or a sweep's variant, `pdk` one of its PDKs, and `postlayout = True`
reads the extracted netlist where a trace is of a test or of the look's own. It
states its block's `simulation_stages` where a trace has `measures` and that
isn't the default, as a sweep does ([sweeps.md](../sweeps.md)). Every target is
`testonly`.

- **The block's pools are named, not found.** A block's provider carries none of
  its pools, so the macro names them by the block's and the PDK's names, as the
  block's own views do. The sign-off pools are private to their package today;
  they become as visible as the spec's.
- **A pool of the look's own takes what its block's check's pool takes**: the
  block, its schematic's or its extracted netlist with the layout and LVS that
  the second needs, and the files of its child forms where it has them. A
  sweep's variant passes no child forms today, so the look's macro is where that
  is added.

| Target | Builds | Simulates |
| -- | -- | -- |
| `<name>_check` | A test: the file's check against the bench and the spec, and, of traces with `measures`, the first planning round on the schematic's netlist. | No |
| `<name>_plan` | A listing: each call that the look will export. Of a pool of its own, each first-round session with its request's digest and whether the block's check plans it too; a search's later stages are listed as not yet planned. | No |
| `<name>` | The tables. | A pool of the look's own, and the block's where they aren't built. |
| `<name>_python` | Runs a script with PyArrow on the tables, building them first ([below](#pyarrow)). | As `<name>` |

`<name>_check` is the only one that isn't tagged `manual`. It proves the names,
the conditions, the columns' units, each term that a block's pool must have
saved, and each path that the schematic has. It doesn't prove a path that only
the extracted netlist has, nor anything that a search plans after its first
stage.

### The tables

The action that writes them reads the look's file and, of each pool that a trace
reads, its plan with each invocation's history, each stage's simulations and
index, and its results' directories; of a spec's pool or the look's own, also
the collected extractions. `<name>` is its output, a directory of Arrow IPC
files whose metadata states the block, the PDK and which netlist.

- **`calls.arrow`**: a row for each call that a trace exports or plans. Its key
  is the trace and the call's id in its pool, the runner's
  `<test>/<index>/<measure>/<sample>` or a sign-off pool's stored entry. Its
  columns are the measure or the hook, the condition as it was written and as it
  was simulated, which differ where an instance states `at = pvt(...)` and where
  a stored entry stands for several passive corners, each as corner, passive
  corner, temperature, supply, the block's own axes and gradient, the sample,
  and the call's status with its error's words where it has one.
- **`figures.arrow`**: a row for each field of each call's result, as its
  measurement type extracted it. Its columns are the call, the field's path as a
  spec writes it, `cycles[1].reset_low` or `voltages["tail"]`, its kind, and its
  value: a quantity's number and unit, a number, a boolean as 0 or 1, or a
  string's text. A figure that its type left unset has a row with no value. A
  hook's call has no figures: what sign-off reads of it is in its report.
- **`plots.arrow`**: a row for each exported plot. Its key is its call, stage,
  simulation and analysis, which are stable across builds. Its columns add its
  seed, its session's digest, its number of rows, whether its analysis
  completed, and its file.
- **`plots/<n>.arrow`**: a plot's axis and its columns, each a float64 column in
  its unit, in the format of a simulated plot, numbered in the order of the
  plots' keys.

Every call has a row whatever became of it
([spec_reductions.md](done/spec_reductions.md#down-to-the-waveform), "Every
planned call has a status"). Values are the solver's doubles; nothing is
thinned.

### A look and its measurement type

A test's trace and a trace of the look's own read a measure, whose type does
what it does in a check.

| Stage | Whose | What it does |
| -- | -- | -- |
| Plan | The type's | Which analyses, with what stimulus, stop and step. |
| Columns | The look's | Combine the vectors of one plot, row by row. |
| Extract | The type's | Figures along the axis: crossings, settling, interpolation. |
| Reductions | The spec's | Across calls: `worst`, `sigma`. |

- **A look reads the plots that the type reads.** A trace of the look's own may
  save one more net ([below](#saving-a-net-that-the-type-doesnt)). No trace
  changes the analysis: other stimulus is another instance of the type.
- **A call is often several plots.** The StrongARM's `threshold` is a search of
  three stages and four transients. A trace exports each, with its stage in
  `plots.arrow`. What a stage means is the type's and in no table.
- **A look can't pick one simulation of a call.** A measure that plans 24
  searches plans them all. The way to fewer is an instance written in the look
  with fewer of them.
- **The type's figures stand beside the plots**, in `figures.arrow`, so
  `decision_time` is next to the waveform that it was read of.
- **A column can prepare a figure's input and can't compute the figure.** The
  loop gain type computes `T / (1 - T)` of its response and then finds where it
  falls to 1; a look can write the first and not the second. Where a look's
  arithmetic and a type's differ, the type's figure is what was judged.
- **A figure that a spec should hold is a type's.** A look can show the least of
  `v("DUT/tail") - v("DUT/ref")`; for a spec to hold it, a type bounds it.

### What a look simulates

A trace of a test or a hook simulates nothing: it reads the block's pool.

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
  whatever else its stage holds. A trace that names a check's measure at one of
  its conditions gets the check's session.
- **A Monte Carlo sample's session is its PDK's whole chunk of seeds**,
  whichever samples are planned, so one sample of a transient population gets
  the check's session.
- **Operating points and AC analyses merge**, those of one stage whose decks
  differ only in their sources' DC values, in the order of their digests
  (`ledare/toolbox/ngspice/merge/lib.rs`). A look that plans fewer of them than
  a check gets another session, and it solves. The merge holds each member's
  results to be the same, to the bit, whatever shares its session.
- **A saved net is in the deck.** A look that saves one more gets another
  session for each simulation that saves it.

For either kind of trace:

- **Changing `columns` or `window` solves nothing** while the nets that it saves
  stay the same. Only the action that writes the tables runs again.
- **The tables are the target's declared outputs**, so a build that names the
  look downloads them from a remote executor, and nothing else.

`<name>_plan` shows a pool's sharing before anything solves: a session whose
digest the block's check also plans is one that a cache can answer.

### Saving a net that the type doesn't

In a trace of the look's own, a term of a net inside the block that the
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
- **In a postlayout look a path may name a node that only the extracted netlist
  has**, a piece of a wire such as `DUT/opb.t3`, which the walk of an extracted
  block's cards finds today and the schematic's refuses. A bench can't, as its
  paths are read on both netlists.

## A failed simulation is its call's status

Today a session fails where ngspice doesn't find an operating point or aborts an
analysis ([simulations.md](../simulations.md#when-an-analysis-doesnt-complete)),
and its action with it. This proposal keeps the judgment and changes what
carries it. A simulation isn't supposed to fail, and where one does the next
thing to do is to find out why; the record is for that, and nothing here reads
data out of a session that failed.

### What the solve program writes

- **Which failures.** The bundled ngspice states on its error stream what became
  of each analysis. Where it states that one aborted, the kernel records it and
  exits 0. Each of ngspice's other errors stays its action's failure until it is
  shown to be the circuit's ([open questions](#open-questions)). So do a
  deadline, a machine's fault, a caller's mistake, a deck command that the
  kernel refuses, an analysis interrupted or resumed, and output that the kernel
  can't read. None of those is cached.
- **Which analysis.** A status line names its command and nothing else. The deck
  writes each analysis's plot straight after it, so the first plot written after
  an aborted analysis is that analysis's, cut short, and its file's name gives
  its seed, its index and, in a merged session, its member. The kernel places a
  failure this way today, in the words of its error.
- **What follows it.** Every analysis after a failed one in the same reading of
  the circuit is recorded as failed with it. A seed reads the circuit again, so
  the analyses of later seeds stand. In a merged session of several operating
  points, one that fails takes those after it.
- **The record.** A session's result gains its failed analyses: each one's
  plots, ngspice's words of it, and the tail of the log.
- **The plots.** Every plot that the request names is written, as Bazel needs
  and as the plot's rule holds: its request's table exactly. A completed plot is
  as today. A cut-short plot holds the rows that ngspice simulated and a mark in
  its metadata. A plot that ngspice wrote nothing of holds its table with no
  rows and the mark. No file is empty: a file of no bytes stays what readers
  take it for today, no plot.
- **The capture is untouched.** The operating point that a deck keeps after its
  analyses already writes a marker where it isn't found, and fails nothing.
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
| A sign-off pool's planners and readings | Don't run. | What each does today of data that it can't read, in ngspice's words: a planner's action fails, and the readings record their entry's failure. A report action still fails where its check can't run. |
| A sweep's table | The failed action, from the build's events. | The variant's report, as of any test that fails. |
| A look's tables | None. | The cut-short plot's table, marked in `plots.arrow`; the call has no figures. |

- **A call is failed where an analysis of a simulation that it reads is.** In a
  Monte Carlo session of several seeds, the seed whose analysis failed is failed
  and the later ones are measured, as sessions of each seed alone would give.
- **No failure becomes a successful sample.**
- **A failed session is cached**, as any result is, and isn't simulated again.
- **A sign-off check still fails its build.** What changes for it is that the
  failure is cached, its words are ngspice's, and a hook's trace shows the
  activity's plot up to where it stopped.

### What it costs once

The plot's mark and the session's record change the kernel, which is an input of
every solver's action. So the step that changes it simulates every session of
every project again, once. The readers change first, in a step that leaves the
kernel as it is.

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
so that a session that one pool simulated is a cache hit for every other.
[project_template/.bazelrc](../../project_template/.bazelrc) carries them
commented out. Without them a pool of a look's own simulates again every session
that its block's check simulated, and so does a sweep's variant. This proposal
sets them in the template. A trace of a test or a hook doesn't need them.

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
   names its entries.
2. **One check isn't `manual`.** A look's is `<name>_check` above. A sweep's is
   a test of the first planning round of each variant's schematic pool, at each
   PDK that the sweep names and with its `tests`. That round builds the
   variant's parameters and netlist, needs no layout and solves nothing. It
   doesn't prove a variant's layout, its post-layout pool, or what a search
   plans later.
3. **It says what question it answers**, a look in its traces' `doc` and a sweep
   in a comment above it. Its results stay build outputs.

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
when the format was chosen ([arrow_waveforms.md](done/arrow_waveforms.md)). A
table's query, choosing and grouping calls, is PyArrow's, and what a calculator
does with a waveform is numpy's.

## A worked exploration

The trial that the steps run, on the StrongARM on gf180mcuD. Nothing of it has
been run.

1. **Read what the check judged.** A trace of the test `decisions` at the
   condition whose decision time is the worst, with `v("clk")` and
   `v("outp") - v("outn")`. With the check built, building the look runs no
   solver's action, with path mapping or without. `figures.arrow` holds each
   cycle's `decision_time`, and the plot's table the waveform that it was read
   of.
2. **Ask what the tail did.** A trace of `bench().decisions` at that condition
   with `v("DUT/tail")`. `<name>_plan` shows a digest that the check doesn't
   plan, and the transient solves once. The type's figures are the same, to the
   bit.
3. **Change the calculation.** Add `power := -v("vdd") * i("VDD")` and a window
   on the second period. No solver's action runs.
4. **Look at a failure.** A condition at which the transient aborts. The call is
   failed in `calls.arrow`, the plot's table ends where ngspice stopped, and the
   block's report has its other tests.
5. **Read what sign-off simulated.** A trace of an activity, with a net inside
   the block and a device's terminal's current. No solver's action runs.
6. **Build it remotely.** With a remote cache and
   `--remote_download_outputs=toplevel`, the tables arrive and the pools' plots
   don't.

## What it gives up

- **A look can't change an analysis, or pick one simulation of a call.** Either
  is an instance written in the look, and a look of a long search costs the
  search.
- **A column can't measure.** Whatever reads along the axis is a script on the
  table or a measurement type.
- **A look's arithmetic can drift from its type's.** The loop gain's phase is
  unwrapped along the sweep and a column's isn't; the type's figures are beside
  the table to say which was judged.
- **An operating point that isn't found has no plot to show.** A look gives
  ngspice's words and the tail of its log.
- **A trace of a test or a hook shows what its pool saved and no more.** Should
  a solver's action one day write less, it shows less.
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

## Where the code stands

Read on main at fd824c4d6, partly through the two reviews' citations. Nothing
was run.

- **The format** (`ledare/spec/format`) reads two kinds of file, a bench and a
  spec, into one model (`format.proto`), in which a test has conditions,
  measures, derived values, expectations and `after_layout`. `structure.rs`
  refuses a test whose `expect` is empty. A spec's tests, and its DC states and
  activities together, are dicts keyed by name; one file names another's entry
  in one place, `bench().<name>`. Expressions are the quantities' crate's
  (`ledare/quantity/evaluator.rs`), which evaluates one real value a condition;
  a column's evaluator, over rows and complex values, is new.
- **The runner** (`ledare/spec/runner`) reads the bench's and the spec's text
  itself and checks them (`load.rs`). `plan.rs` plans a call for each test,
  condition, measure and sample, its id `<test>/<index>/<measure>/<sample>`.
  Before that it reads a test's `after_layout`, whether its expectations read
  the layout, its reductions' groups of conditions and its limits' units; a test
  with no expectations passes each. The one filter is `--test`, which a sweep's
  `tests` sets; none is of conditions or samples.
- **A block's pools** (`ledare/ledare.bzl`, `ledare/spec/simulation.bzl`): the
  spec's, `<block>_<pdk>_simulations` and `..._postlayout_simulations`, and
  sign-off's, `..._electromigration_simulations`, `..._hot_carriers_simulations`
  and `..._symmetry_simulations`, each `manual`. Every one gives its plan, each
  stage's simulations and index, and its results' directories
  (`SimulationsInfo`); a spec's also gives `extracted.binpb` (`RunnerPoolInfo`).
  The block's own provider carries none of them. The sign-off pools are visible
  to their package alone.
- **A pool's rounds**: a planning round and a results target for each stage,
  counted when BUILD files load. The solver's template declares each session's
  `session.binpb` and each of its plots from the markers that the compile
  program writes of the request's outputs.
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
- **Sign-off's pools** (`ledare/toolbox/signoff/pools`,
  `ledare/signoff/measure`) simulate the circuit that the layout drew, not the
  extracted netlist. The electromigration pool plans each DC state and each
  activity at each condition of the use, which is the requirements' lifetime;
  the hot carriers' plans the activities. A plan holds stored entries,
  `bench/<k>`, one for the conditions that differ only in a passive corner that
  changes nothing, and which condition a stored entry stands for is rebuilt by
  the planners' own code, as the readings' program does. An activity's transient
  is of the block drawn flat into its testbench (`transform.rs`): its inner nets
  are the testbench's, and a 0 V source meters each device's terminal. A DC
  state is two stages of operating points.
- **A sweep's variant** (`ledare/ledare.bzl`, `_sweep_variant`) is how another
  package builds a block's pools: it takes the block, its measurement types and
  a stated `simulation_stages`, is `testonly`, and passes no child forms.
- **The plots** (`ledare/sim/waveforms`): the crates `waveforms_write` and
  `waveforms_read` write and read a plot, the reader through a memory map. Its
  `column_from` and `values` read rows from one onward and chosen rows, for the
  sign-off readings alone (`ledare/signoff/plots.rs`).
- **The kernel** (`ledare/toolbox/ngspice/solver/lib.rs`) decides after ngspice
  exits: `incomplete` reads the bundled ngspice's status lines, which name a
  command and its outcome, and places a failure between the plots written before
  and after it; then ngspice's exit and `reported_error`. ngspice's raw files,
  the cut-short one among them, are then in the kernel's scratch directory,
  which is removed. Plots are converted only after the checks pass.
  `Header::plot` refuses a plot of no points. The kernel publishes no file of no
  bytes; readers take one for no plot, from before. `SessionResult`
  (`ledare/sim/session.proto`) has no field for a status or an error.
- **A call's error exists already, in extraction alone.** Where the runner can't
  read a session's data it records the call's refusal without asking its type
  (`rounds.rs`), the report records the first at each condition as a `TestError`
  (`spec_report.proto`), and the verification view shows it. In a search's
  advance the same fails the round. A plan's invocation has no state for one
  that ended in an error (`preparation.proto`).
- **Sign-off's readers**: its planners read a stage's data before they advance,
  and its readings' and its symmetry's programs take a plot that they can't read
  for a fault.
- **Probes**: nine bindings in five benches, the resistor preamplifier's, the
  double tail's `precharged` and three framework tests'. The checker splits at
  the first dot (`check.rs`), the walk is `ledare/sim/compile/probed.rs`, and
  `ProbedNet.name` gives the figure's key (`measurement_type.py`).
- **Wheels**: `requirements.in` and `requirements_lock.txt`, for Linux x86-64
  and both macOS architectures, with numpy at 1.26.4 and no pyarrow.

## Steps

Each lands as a change of its own with the docs and the decisions that it
touches, and every test passes after each. No project uses a look before the
last of them, so the order is the implementation's: what reads a pool that
exists comes before what plans one.

00. **A reading test**, as the spec reductions' was: agents write looks from a
    draft of the guide and say what tables they expect. It may rename `look`,
    `trace`, `hook`, `columns` and `window`.
01. **A probe's path with a slash.** The checker, the walk, the figure's key,
    the Python type API, the five benches, the two specs and the tests.
02. **Path mapping in the project template**, with what the guide says of a
    local spawn strategy.
03. **The file and its check.** The format's third root with its three kinds of
    trace, its checker and printer; `ledare_look` with `<name>_check`, of traces
    of a test and of a hook.
04. **A test's tables.** A third crate of the plots' package for a table of
    strings and numbers; the action over the block's spec pool; bare terms,
    `analysis`, the window, `measure` and `samples`; `<name>` and `<name>_plan`.
    Leg 1 of the trial.
05. **PyArrow and the guide.** The pinned wheel and its two targets; a guide,
    `docs/looks.md`, its row in the reading map, and the macro in the public
    Bazel surface's list. Leg 6 against a remote cache.
06. **A hook's tables.** The sign-off pools visible; a stored entry's conditions
    from the planners' code; an activity's inner nets and its devices' metered
    currents; a DC state's two stages. Leg 5.
07. **A pool of the look's own.** The runner's planning of fixtures, conditions
    and populations apart from a spec's validation, so that a trace plans as a
    test does; the pool with what its block's check's takes, child forms among
    them; the first planning round in `<name>_check`, and digests in
    `<name>_plan`.
08. **A look's own saves and instances.** The list of a look's saves in the
    compile contract, the deck and the index, with the tests that an empty list
    changes no request and that a type's figures are the same with a save as
    without; a node of an extracted netlist alone; a measure written in the
    look. Leg 2.
09. **A failure's readers.** The record in a session's result and the mark in a
    plot, read and not yet written; the plots' reader refusing a marked plot; a
    plan's invocation that ended failed; a search's advance and a call's
    extraction of one; the report and the view; the in-process error; the
    sign-off planners' and readings' words; the look's tables. Tested on
    sessions that a test writes. The kernel is as it was, so no session
    simulates again.
10. **A failure's writer.** The kernel records an aborted analysis and exits 0;
    the solve contract and the plot's rule; the test of a failed seed between
    two that complete. Leg 4, and a check whose report stands with one call
    failed. Every session simulates again once.
11. **Expressions.** A column's evaluator over rows and complex values; formulas
    and labels; `phase`, `real` and `imag`. Leg 3.
12. **Looks and sweeps checked in.** A variant's layout targets and tables
    `manual` in a sweep, a sweep's check that isn't, and the guides' advice.

Steps 1, 2, 9, 10 and 12 don't need a look and can land in any order among
themselves, 9 before 10.

## What it changes of the decisions

Each by its first words.

In [decisions/specs.md](../internal/decisions/specs.md):

- "A type's roles are the fields of its parameters message whose types are ...":
  a probe's path with a slash and its figure's key (1).
- "The format grows by additions, ...": followed, a renamed form having no
  refusal of its own (1).
- "A spec check's extractions, a search's advances and a spec view's show calls
  name each analysis's plot ...": the look's tables are one more reader (4), and
  they alone read a marked plot (9).
- "Every session's result reaches a search's advance or an extraction after
  ...": a session that failed no longer fails an advance's round; its call ends
  failed (9). A result that the filesystem fails to give still fails the action.
- "A block's test or script that measures beyond its spec runs its bench's ...":
  a look is how a waveform is read in Bazel; `data_run` stays for a script that
  measures (4).
- "Sweeps run the block's own spec, through layout, as Bazel targets: ...":
  nothing that a wildcard reaches simulates or draws, with a check that isn't
  `manual` (12).
- New entries: a look's file and its three kinds of trace; the rule that admits
  a word to a column, and a complex value's words; the tables and their keys; a
  look's saves beside a type's probes.

In
[decisions/netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md):

- "Probes walk the circuit.": the path's separator, and a node of the extracted
  netlist alone in a postlayout look (1, 8).
- "A simulated series is an Arrow IPC file, which the crates `waveforms_write`
  and `waveforms_read` ...": a third crate of that package names Arrow types,
  for the look's tables, and the look's Python targets name PyArrow (4, 5). A
  plot's mark is the two crates' (9).
- "A solver session is keyed by its request: every pool's stage's sessions are
  ...": the two lines are the template's default, and a project's to remove (2).
- "In-process callers drive a PDK's two programs through a driver in Rust, ...":
  the driver raises a recorded failure as it raises a failed solve (9).

In [decisions/signoff.md](../internal/decisions/signoff.md):

- "A report action fails where its check can't run; ...": kept. A sign-off
  pool's failed simulation fails the action that reads it (9).
- "A sign-off pool of a check of a layout plans, simulates and reads one stored
  entry ...": the look's tables read a stored entry's conditions as the readings
  do (6).

In [the ngspice simulator's](../../ledare/toolbox/ngspice/docs/decisions.md):

- "A session fails where ngspice didn't complete an analysis, or interrupted
  one, ...": an analysis that aborts is recorded, and one interrupted or resumed
  still fails its action (10).
- "A PDK's solve program solves one session's request into the directory that
  its caller gives, ...": a solve program may record a simulator's failure as
  its session's result, and exit 0 (10).
- "A session's plot is its request's table exactly, in both directions.": of a
  marked plot too, with fewer rows or none (10).

[simulations.md](../simulations.md#bazel-ownership-and-caching) says "Failed or
missing analyses fail their action; no error becomes a successful sample". Its
second half stays (10).

## Open questions

1. **The names**, which the reading test may change.
2. **Whether a trace always states its `analysis`.** Stating it only where a
   call's simulations mix kinds is shorter, and a trace then changes meaning if
   its type adds an analysis.
3. **Which of ngspice's errors are a circuit's.** An analysis that it states
   aborted is. How an operating point that isn't found shows in its status
   lines, and what it writes of that analysis's plot, weren't read; nor was what
   `not-started` is said of. Each is recorded once a test shows what ngspice
   does.
4. **Whether a project that builds no look fetches PyArrow's wheel.** Not
   determined. If it does, the wheel goes in a lock of its own.
5. **A hook's trace of a DC state.** Its pool simulates a state in two stages,
   the state's operating point and then each device held at its terminals'
   voltages. Which stage a term reads, a net of the first and a device's current
   of the second, is for step 6, with how a stage's simulations name their
   stored entry.
6. **The hot carriers' pool's kept quantities**, each device's channel current
   and the saved device currents. A trace of `pool = "hot_carriers"` reads nets
   and metered terminals as the other does; a term for what that pool alone
   keeps waits for a look that wants one.

## Not proposed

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
- **Another tolerance, method or solver for one session.** That is still a deck
  run by hand. A better simulator removes most of the need and not all: a
  tolerance is a parameter of any solver. A supported way to run one session is
  a proposal of its own.
- **A look in the spec's file.** A spec is an input of planning, reports and the
  datasheet, and a look must be writable where a spec isn't: in a scratch
  package, in another module, or of a sweep's variant.
- **A look as BUILD attributes alone**, which would do for naming a call and not
  for conditions' algebra, formulas or columns.
- **A command line or an in-process path.** Neither is a declared output, so
  neither works with a remote executor.
- **A trace of the symmetry check's pool**, which simulates the typical DC state
  at one condition and then fixtures of its planner's own.
- **A device's current in a pool of the look's own.** An activity's pool meters
  it; a measurement type's simulation doesn't.
- **SQL, DuckDB, Polars or DataFusion.** PyArrow reads the tables, and each of
  the others can be added when a look needs it.
- **A viewer.** Ledare's own or another's, later, on the same tables.
- **Words for decibels**, which #395 decides.
- **A noise analysis's spectra, and the operating point's capture, as tables.**
  The first needs terms of its own. The Schematic tab shows the second.
- **A fixture with no measurement type**, a raw analysis as a library type with
  an empty result.
- **One spelling for a placed block's net across authored files and sign-off
  tables.** The colon does a job there
  ([above](#a-probes-path-is-written-with-a-slash)).
- **A switch for the removal of stale results**, which a remote executor wants.
  It belongs with remote execution.
- **A database of runs.** A look's tables are a build's outputs.
