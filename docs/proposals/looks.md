<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: looks, a block's waveforms as tables

Status: proposed on 2026-12-10, from a design discussion with the lead, with its
[steps](#steps). Nothing is built.

Ledare says whether a block meets its spec. It has no good answer to "what did
this node do". The spec reductions proposal stated the problem and left it to a
proposal of its own
([Down to the waveform](done/spec_reductions.md#down-to-the-waveform)); this is
that proposal.

It adds a **look**: a file in the spec's format that names measures of a block's
bench at conditions, and the columns to read of their waveforms. Bazel builds it
as a simulation pool of its own and writes Arrow tables. Four smaller changes
come with it:

1. **A failed simulation becomes its call's status**, in every pool. A check
   then has a report where one analysis aborts, and a look shows the plot that
   ngspice left.
2. **A probe's path is written with a slash**, `DUT/tail`, in a bench as in a
   look.
3. **Path mapping is on in the project template**, so that a look of a call that
   a check simulated simulates nothing.
4. **Looks and sweeps may be checked in**, with every target that simulates
   tagged `manual` and one cheap check that isn't.

It is for agents first. A viewer comes later and separately, and would open the
same tables. It doesn't reduce what a solver's action writes, the other problem
of that section ([Not proposed](#not-proposed)).

## What is missing today

- **A waveform has three readers, and none is made for exploring.** The
  verification view draws a type's figures and a call's saved curves, thinned to
  300 points a curve within 2 MB a check (`ledare/view/spec/curves.rs`). A
  Python script on `data_run` measures in process, outside Bazel. A pool's plots
  are Arrow files in Bazel's output tree, laid out for the runner: a file is
  named by its seed and index, in a directory named by its request's digest, and
  which measure and condition it is of is in binary requests.
- **Agents read the output tree.** Nothing documents it, and it stops working
  with a remote executor: Bazel then downloads only the outputs that a build
  asks for by name (`--remote_download_outputs=toplevel`, its default), and a
  pool's plots are intermediate.
- **A net inside the block is in no plot** unless a measurement type saves it as
  a probe. Otherwise it is in the operating point's capture alone, at one point.
- **A simulation that fails leaves nothing.** The solve program writes a
  session's directory whole or not at all, and a failed action has no outputs.
  So a transient that aborts can't be looked at, and its pool's check has no
  report. Bazel caches no failed action, so every build simulates it again up to
  where it fails.

## A look

### The file

A look of the StrongARM's decisions, `slow_decision.look`:

```python
period = r().clock_period
slow = corners("ss") * temperatures(125) * sweep("common_mode", q("0.8 1"))

look(
    traces = {
        "slow_decision": trace(
            conditions = slow,
            measures = [bench().decisions],
            columns = [
                v("clk"),
                vod := v("outp") - v("outn"),
                tail := v("DUT/tail"),
                power := v("vdd") * i("VDD"),
            ],
            window = (period, 2 * period),
            doc = """
                Why the decision time is longest at ss, 125 degC and a high common mode.
            """,
        ),
    },
)
```

- **It is the spec's format with another root word.** The formulas, the
  condition words, `bench()`, `r()`, `p()`, `condition()`, `monte_carlo(...)`,
  `doc`, comments, the canonical text and the checker are the spec's
  ([bench_format.md](../bench_format.md)). The crate that reads a bench and a
  spec reads a look as a third kind of file.
- **A trace is a test without expectations, plus what to read.** Its
  `conditions` are written as a test's are, and a trace without them runs at the
  nominal condition. Its `measures` are instances of the bench, each named by
  its name there, and `monte_carlo(bench().offset, samples = 30)` as a spec
  writes it. Its `columns` and `window` are below.
- **`samples = [17]`** keeps those members of each population that the trace
  measures. Without it every sample is planned.
- **It reads the bench and not the spec.** A call is a measure at a condition,
  so a trace that names a measure at a condition that a test has plans the
  test's request. It restates the conditions that it wants, which are most often
  fewer.
- **Nothing reads a look.** No spec, no bench and no measurement type does, so a
  look can't change a verdict. A spec still refuses a test with no expectations.

### Columns

A column is an expression over the vectors of one plot, evaluated row by row.

- **Two terms name a vector.** `v("outp")` is a net's voltage and `i("VDD")` is
  a voltage source's current, each of the fixture by its name. `v("DUT/tail")`
  is a net inside an element of the fixture, by its path
  ([below](#a-probes-path-is-written-with-a-slash)).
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
- **An AC plot's vectors are complex**, and arithmetic on them stays complex.
  `abs(x)` is a complex value's magnitude, as numpy's is and as the gain types
  compute it. `phase(x)` is new: its phase in degrees, within −180 and 180.
  `real(x)` and `imag(x)` are added when a look first needs them.
- **An expression has a name where it is computed.** A formula at the top of the
  file names one that isn't exported, `t = v("out") / v("inp")`. A label in
  `columns` names one that is, `loop := t / (1 - t)`. A column may read a
  formula or a column before it. A bare term needs no label and is named by its
  vector.
- **A trace exports the plots of one kind of analysis.** Where its calls'
  simulations run more than one kind, it says which, `analysis = "tran"`.
  `"ac"`, `"dc"` and `"op"` are the others. A noise analysis's spectra need
  terms of their own, which this doesn't propose.

### The window

`window = (start, stop)` limits the exported rows to a range of the plot's axis,
in the axis's unit: the second clock period above. The rows are the solver's
own, from the last at or before `start` to the first at or after `stop`, so that
a reader can interpolate at either end. Without it every row is exported.

It is applied when the table is written and changes no simulation. A window in
the solver's request would differ from the measurement type's own request, which
the type's extraction and a search's advances read whole
([Not proposed](#not-proposed)).

### The target

```starlark
load("@ledare//ledare/look:look.bzl", "ledare_look")

ledare_look(
    name = "slow_decision",
    src = "slow_decision.look",
    block = "//blocks/strongarm",
    pdk = "gf180mcuD",
    simulation_stages = 4,
)
```

The file says what to simulate and read. The target says of what: `block` is a
block, a variant or a sweep's variant, `pdk` one of its PDKs, and
`postlayout = True` reads the extracted netlist. It states its block's
`simulation_stages` where that isn't the default, as a sweep does
([sweeps.md](../sweeps.md)). Every target is `testonly`.

| Target | Builds | Simulates |
| -- | -- | -- |
| `<name>_check` | A test: the file's check, and the first planning round on the schematic's netlist, which finds each path inside the block. | No |
| `<name>_plan` | The calls and the sessions that the look will run, as text. | No |
| `<name>` | The tables. | Yes |
| `<name>_python` | Runs a script with PyArrow on the tables ([below](#pyarrow)). | As `<name>` |

`<name>_check` is the only one that isn't tagged `manual`.

### The tables

`<name>` builds a directory of Arrow IPC files:

- **`calls.arrow`**: a row for each planned call, with its trace, its measure,
  its condition's axes, its sample, and its status with the error's words where
  it has one.
- **`figures.arrow`**: a row for each figure of each call's result, as its
  measurement type extracted it: the call, the figure's path, its value and its
  unit.
- **`plots.arrow`**: a row for each exported plot, with its call, its stage and
  simulation, its seed, its session, its number of rows, whether its analysis
  completed, and its file.
- **`plots/<n>.arrow`**: a plot's axis and its columns, each a float64 column in
  its unit, a complex one as two, in the format of a simulated plot.

Every planned call has a row whatever became of it
([spec_reductions.md](done/spec_reductions.md#down-to-the-waveform), "Every
planned call has a status"). Values are the solver's doubles; nothing is
thinned.

### A look and its measurement type

A look names a measure, so the measure's type does what it does in a check.

| Stage | Whose | What it does |
| -- | -- | -- |
| Plan | The type's | Which analyses, with what stimulus, stop and step. |
| Columns | The look's | Combine the vectors of one plot, row by row. |
| Extract | The type's | Figures along the axis: crossings, settling, interpolation. |
| Reductions | The spec's | Across calls: `worst`, `sigma`. |

- **A look reads the plots that the type reads.** It may add a vector, a net
  inside the block. It can't change the analysis: other stimulus is another
  instance of the type, with other parameters.
- **A call is often several plots.** The StrongARM's `threshold` is a search of
  three stages and four transients. A trace exports each, with its stage in
  `plots.arrow`. What a stage means is the type's and in no table.
- **The type's figures stand beside the plots**, in `figures.arrow`, so
  `decision_time` is next to the waveform that it was read of.
- **A column can prepare a figure's input and can't compute the figure.** The
  loop gain type computes `T / (1 - T)` of its response and then finds where it
  falls to 1; a look can write the first and not the second. Where a look's
  arithmetic and a type's differ, the type's figure is what was judged.
- **A figure that a spec should hold is a type's.** A look can show the least of
  `v("DUT/tail") - v("DUT/ref")`; for a spec to hold it, a type bounds it.

### What a look simulates

A look's pool is planned by the runner as a check's is, so its requests are the
measurement types' own.

- **A call that a check simulated is a cache hit**, where path mapping is set
  ([below](#path-mapping-in-the-project-template)): a solver session is keyed by
  its request. A Monte Carlo sample's session is its PDK's chunk of seeds, the
  check's.
- **Some sessions solve again.** Operating points and AC analyses of one stage
  that differ only in their sources' DC values simulate in one session, and a
  look's stage holds fewer of them than a check's.
- **A net that the type doesn't save is another request.** The look's
  simulations then carry one more probe, and solve.
- **Changing `columns` or `window` solves nothing.** Only the action that writes
  the tables runs again.
- **The tables are the target's declared outputs**, so a build that names the
  look downloads them from a remote executor, and nothing else.

## A failed simulation is its call's status

Today a session fails where ngspice doesn't find an operating point or aborts an
analysis ([simulations.md](../simulations.md#when-an-analysis-doesnt-complete)),
and its action with it. This proposal keeps the judgment and changes what
carries it.

- **The solve program records the failure and exits 0.** Where the bundled
  ngspice states that an analysis aborted, or that an operating point couldn't
  be found, the session's result names that analysis, with ngspice's words and
  the tail of its log. Its plots are written: those that completed as they are,
  the one cut short with what ngspice simulated, marked incomplete, and one that
  ngspice wrote nothing of as an empty file. A session is still written whole or
  not at all.
- **Everything else still fails the action**: a deadline, a machine's fault, a
  caller's mistake, a deck command that the kernel refuses, and output that the
  kernel can't read. None is cached as a result.
- **A call is failed where an analysis that it reads is.** The runner answers it
  with ngspice's words and doesn't ask its type, the way it answers a call whose
  plot it can't read today. A search's call ends there. In a Monte Carlo session
  of several seeds, the seed whose analysis failed is failed and the others are
  measured, as sessions of each seed alone would give.
- **A report has the rest.** The failed call's test fails, with the error at its
  condition. A reduction over a group that holds it is an error, never a figure
  of the members that remain, as a refused extraction's is today. No failure
  becomes a successful sample.
- **A failed session is cached**, as any result is, and isn't simulated again.
- **A look shows what was simulated.** The cut-short plot's table is exported,
  marked in `plots.arrow`, and the call has no figures.
- **No extraction reads an incomplete plot.** The mark is the plot's own, so a
  reader that didn't ask the session's result refuses it too.

## A probe's path is written with a slash

A bench binds a probe today as `probes = ["DUT.tail"]`. It becomes
`probes = ["DUT/tail"]`, and a look's `v("DUT/tail")` is the same path.

- **A net's name may hold a dot and never a slash.** The circuit's rule allows
  generated names such as `R1.b` and `d[3]` (`ledare/circuit/names.rs`), and an
  instance's name is an identifier. So with a dot the probe's walk needs a
  tie-break, a net of the name before an instance of it. With a slash the last
  part is the net and the parts before it are instances, with no rule.
- **It is what the other authored files write.** Intents, stick diagrams and
  procedural layouts name a placed block's net or device `X1/clk` and `X1/M1`.
- **A figure's key follows**: `X1/mid` of `DUT/X1/mid`, where it is `X1.mid`
  today.
- **`DUT.inp` in a wire stays** an element's pin.
- **The dotted form is refused** with what to write, as the format refuses its
  earlier forms.

The sign-off tables' `X1:mid` and `X3/X1:M1/M2` stay as they are. There the name
after the colon can be a matched group, whose members a slash joins, so the
colon marks where the path ends.

## Path mapping in the project template

Two lines of a project's `.bazelrc` key a solver session by its request alone,
so that a session that one pool simulated is a cache hit for every other.
[project_template/.bazelrc](../../project_template/.bazelrc) carries them
commented out. Without them a look simulates again every call that its block's
check simulated. This proposal sets them in the template.

The cost is what the template's comment states: the lines act on the whole
build, they change the keys of every Rust, C++ autoconf and Clippy action once,
and the solver's actions then need a sandboxed or remote spawn, so
`--spawn_strategy=local` fails them. A project that can't have that comments
them out, and its looks simulate.

## Looks and sweeps in version control

A look or a sweep that a block's README or a decision cites is worth keeping
beside the block: a figure in the README then names the target that reproduces
it. Three rules make that safe.

1. **Every target that simulates or draws is `manual`.** A sweep's tests are
   today and its reports aren't, so `bazel build //...` of a checkout that holds
   a sweep builds every variant's checks. They become `manual` too. Building a
   sweep by its name is unchanged.
2. **One check isn't.** A look's is `<name>_check` above. A sweep's is a test of
   each variant's first planning round on the schematic's netlist, which builds
   the variant's parameters and its netlist and solves nothing. So an edit that
   renames a measure, a net or a parameter fails `bazel test //...` and not the
   next person to build the target.
3. **It says what question it answers**, a look in its traces' `doc` and a sweep
   in a comment above it. Its results stay build outputs.

The docs stop sending every sweep to a git-ignored package: a probe goes there,
and one that is cited is checked in.

## PyArrow

Ledare pins `pyarrow` beside its other wheels, in `requirements.in` and the lock
for its three platforms, so that an agent has a reader that it needn't install.
The look's targets alone depend on it, as `ty`, `mdformat` and `psutil` are each
one tool's.

- **`<name>_python`** runs a script, or a line given on the command line, with
  the look's tables' directory as its argument.
- **A library** opens the tables as PyArrow tables, for a project's own Python
  targets.

PyArrow read a prototype of Ledare's plots bit for bit through its memory map
when the format was chosen ([arrow_waveforms.md](done/arrow_waveforms.md)). A
table's query, choosing and grouping calls, is PyArrow's, and what a calculator
does with a waveform is numpy's.

## A worked exploration

The trial that the steps run, on the StrongARM on gf180mcuD. Nothing of it has
been run.

1. **Read what the check judged.** A look of `bench().decisions` at the
   condition whose decision time is the worst, with `v("clk")` and
   `v("outp") - v("outn")`. With the block's check built and path mapping set,
   no session solves. `figures.arrow` holds each cycle's `decision_time`, and
   the plot's table the waveform that it was read of.
2. **Ask what the tail did.** Add `v("DUT/tail")`. The request now saves one
   more net, so its transient solves once. The type's figures are what they
   were.
3. **Change the calculation.** Add `power := v("vdd") * i("VDD")` and a window
   on the second period. Nothing solves.
4. **Look at a failure.** A condition at which the transient aborts. The call is
   failed in `calls.arrow`, the plot's table ends where ngspice stopped, and the
   block's report has its other tests.
5. **Build it remotely.** With a remote cache and
   `--remote_download_outputs=toplevel`, the tables arrive and the pool's plots
   don't.

## What it gives up

- **A look can't change an analysis.** A shorter transient or another stimulus
  is another instance of the type, which a look writes from step 4 on. A look of
  a long search costs the search.
- **A column can't measure.** Whatever reads along the axis is a script on the
  table or a measurement type.
- **A look's arithmetic can drift from its type's.** The loop gain's phase is
  unwrapped along the sweep and a column's isn't; the type's figures are beside
  the table to say which was judged.
- **A third kind of file** to read, check, print and document.
- **A project without path mapping pays a solve** for what its check simulated.
- **A recorded failure is cached.** It is the request's and the simulator's
  alone, so a build gives the same; a failure of the machine's still fails its
  action.

## Where the code stands

Read on main at fd824c4d6. Nothing was run.

- **The format** (`ledare/spec/format`) reads two kinds of file, a bench and a
  spec, into one model (`format.proto`), in which a test has conditions,
  measures, derived values, expectations and `after_layout`. `structure.rs`
  refuses a test whose `expect` is empty. Expressions are the quantities'
  crate's (`ledare/quantity/evaluator.rs`), evaluated to one value a condition.
- **The runner** (`ledare/spec/runner`) reads the bench's and the spec's text
  itself and checks them (`load.rs`). `plan.rs` plans a call for each test,
  condition, measure and sample, its id `<test>/<index>/<measure>/<sample>`, and
  reads no expectation. The one filter is `--test`, which a sweep's `tests`
  sets; none is of conditions or samples.
- **The pools** (`ledare/spec/simulation.bzl`): `spec_pool` takes its bench,
  spec and types from its block. A pool is a planning round and a results target
  for each stage, counted when BUILD files load. The solver's template declares
  each session's `session.binpb` and each of its plots from the markers that the
  compile program writes of the request's outputs.
- **Extraction**: `spec_runner collect` writes `extracted.binpb`, a `Responses`
  of each call's result or error by its id
  (`ledare/spec/measurements/protocol.proto`).
- **A sweep's variant** (`ledare/ledare.bzl`, `_sweep_variant`) is how another
  package builds a block's pools: it takes the block, its measurement types and
  a stated `simulation_stages`, and is `testonly`. Its pools and tests are
  `manual`.
- **The plots** (`ledare/sim/waveforms`): the crates `waveforms_write` and
  `waveforms_read` write and read a plot, the reader through a memory map, with
  `column_from` and `values` to read rows from one onward. The sign-off readings
  find a period's rows with them (`ledare/signoff/measure/extract.rs`).
- **The kernel** (`ledare/toolbox/ngspice/solver/lib.rs`) decides after ngspice
  exits: `incomplete` reads the bundled ngspice's status lines and
  `reported_error` its errors. ngspice's raw files, the cut-short one among
  them, are then in the kernel's scratch directory, which is removed. Plots are
  converted only after the checks pass. `Header::plot` refuses a plot of no
  points. `SessionResult` (`ledare/sim/session.proto`) has no field for a status
  or an error.
- **A call's error exists already.** Where the runner can't read a session's
  data it records the call's refusal without asking its type (`stages.rs`,
  `rounds.rs`), the report records the first at each condition as a `TestError`
  (`spec_report.proto`), and the verification view shows it. A fault of the
  machine's fails the action instead.
- **Probes**: nine bindings in five benches, the resistor preamplifier's, the
  double tail's `precharged` and three framework tests'. The checker splits at
  the first dot (`check.rs`), the walk is `ledare/sim/compile/probed.rs`, and
  `ProbedNet.name` gives the figure's key (`measurement_type.py`).
- **Wheels**: `requirements.in` and `requirements_lock.txt`, for Linux x86-64
  and both macOS architectures, with numpy at 1.26.4 and no pyarrow.

## Steps

Each lands as a change of its own with the docs and the decisions that it
touches, and every test passes after each.

0. **A reading test**, as the spec reductions' was: agents write looks from a
   draft of the guide and say what tables they expect. It may rename `look`,
   `trace`, `columns` and `window`.
1. **A probe's path with a slash.** The checker, the walk without its tie-break,
   the figure's key, the Python type API, the five benches and the tests, and
   the dotted form refused with what to write.
2. **Path mapping in the project template**, with what the guide says of a local
   spawn strategy.
3. **The look of a bench's measures.** The format's third root, its checker and
   printer; `ledare_look` and its four targets; the runner planning a look's
   traces; the tables, with bare terms of nets and sources that the type saves,
   `analysis` and the window; the pinned PyArrow and its two targets; a guide,
   `docs/looks.md`, its row in the reading map, and the macro in the public
   Bazel surface's list. Leg 1 of the trial, and leg 5 against a remote cache.
4. **Expressions, probes and instances.** Columns' arithmetic, formulas and
   labels, `abs` and `phase` of a complex vector; a term of a net that the type
   doesn't save, with the test that the type's figures are the same with the
   probe as without; `samples`; and a measure written in the look, an instance
   of a type that the block's verification names. Legs 2 and 3.
5. **A failed simulation as a status.** The session's result and the plots'
   mark; the kernel; the solver's template; the runner's readers and a search's
   end; the report, the view and the sweep's table; the sign-off pools' planners
   and readings; the look's tables. Leg 4, and a check whose report stands with
   one call failed.
6. **Looks and sweeps checked in.** A sweep's reports `manual`, a sweep's check
   that isn't, and the guides' advice.

Steps 1, 2, 5 and 6 don't need a look and can land in any order among
themselves; 5 before 3 would give the look its failed plots from its first day.

## What it changes of the decisions

Each by its first words.

In [decisions/specs.md](../internal/decisions/specs.md):

- "A type's roles are the fields of its parameters message whose types are ...":
  a probe's path with a slash, its walk without a tie-break, and its figure's
  key (1).
- "A spec check's extractions, a search's advances and a spec view's show calls
  name each analysis's plot ...": the look's tables are one more reader (3), and
  none reads a plot marked incomplete (5).
- "A block's test or script that measures beyond its spec runs its bench's ...":
  a look is how a waveform is read in Bazel; `data_run` stays for a script that
  measures (3).
- "Sweeps run the block's own spec, through layout, as Bazel targets: ...":
  every target that simulates is `manual`, with a check that isn't (6).
- New entries: a look's file and what a trace states; the rule that admits a
  word to a column; the tables.

In
[decisions/netlists_and_simulation.md](../internal/decisions/netlists_and_simulation.md):

- "A simulated series is an Arrow IPC file, which the crates `waveforms_write`
  and `waveforms_read` ...": a third crate of that package writes the look's
  tables, and the look's Python targets name PyArrow (3).
- "A solver session is keyed by its request: every pool's stage's sessions are
  ...": the two lines are the template's default, and a project's to remove (2).

In [the ngspice simulator's](../../ledare/toolbox/ngspice/docs/decisions.md):

- "A session fails where ngspice didn't complete an analysis, or interrupted
  one, ...": an analysis that aborts is recorded, and one interrupted or resumed
  still fails its action (5).
- "A PDK's solve program solves one session's request into the directory that
  its caller gives, ...": a solve program may record a simulator's failure as
  its session's result (5).

[simulations.md](../simulations.md#bazel-ownership-and-caching) says "Failed or
missing analyses fail their action; no error becomes a successful sample". Its
second half stays (5).

## Open questions

1. **The names**, which the reading test may change.
2. **Whether a trace always states its `analysis`.** Stating it only where a
   call's simulations mix kinds is shorter, and a trace then changes meaning if
   its type adds an analysis.
3. **Which of ngspice's errors are a circuit's.** The two that the guide names
   are: an operating point that isn't found, a node with no matrix entry among
   its causes, and an analysis that aborts. Any other stays its action's failure
   until a block shows that it is the circuit's.
4. **What an operating point's failure leaves of its plot**, no points or no
   file, which decides what the kernel writes for it. Not read.
5. **What a sign-off report says of a failed entry.** Its planners and readings
   take the same record; whether its check then lists the entry or fails as it
   does today is for step 5.
6. **Whether a project that builds no look fetches PyArrow's wheel.** Not
   determined. If it does, the wheel goes in a lock of its own.
7. **A sweep's check.** The first planning round is proposed because it draws
   nothing; step 6 confirms that of a variant whose parameters change its
   netlist.

## Not proposed

- **Reduced solver outputs**, a solver's action writing only what its
  measurement asks. A look doesn't need it, and the lead isn't sure it is
  wanted. A look states which vectors and rows it reads, so a later reduction
  would have what it needs. The smaller step for disk is to give the measurement
  API's `Tran` the stored-from time that sign-off's has.
- **A reader of a check's own pool**, exporting a plot that the check already
  simulated without a pool of the look's. It solves nothing without path
  mapping, but it can't add a net or a condition, and it would be a second way
  to a waveform.
- **A window in the solver's request, or an earlier stop.** A later start
  doesn't shorten a solve, as ngspice simulates from 0 and stores from the
  start, and either would give the type's extraction another plot than its own.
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
- **A noise analysis's spectra, and the operating point's capture, as tables.**
  The Schematic tab shows the second.
- **A fixture with no measurement type**, a raw analysis as a library type with
  an empty result.
- **A look of a sign-off pool's entries**, a DC state's or an activity's
  simulations. They are planned by sign-off's planners and not by a measurement
  type, so a trace would name a spec's hook and a planner. It is a design of its
  own.
- **One spelling for a placed block's net across authored files and sign-off
  tables.** The colon does a job there
  ([above](#a-probes-path-is-written-with-a-slash)).
- **A switch for the removal of stale results**, which a remote executor wants.
  It belongs with remote execution.
- **A database of runs.** A look's tables are a build's outputs.
