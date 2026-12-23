<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Looks

A spec says whether a block meets its requirements. A **look** says what a node
did: it reads chosen simulations of a block and writes chosen columns of their
waveforms as Arrow tables, with each call's figures beside them. It is a file in
the spec's format, `<name>.look`, and a Bazel target, `ledare_look`, that builds
the tables as declared outputs. No spec, bench or measurement type reads a look,
so a look can't change a spec's verdict. A test of your own can read its tables
([beyond_the_spec.md](beyond_the_spec.md#a-check-outside-the-spec)).

A look reads from one of three places:

- **What a test of the block's spec simulated**, out of the block's own spec
  pool. Such a query plans nothing and solves nothing of its own: with the
  block's check built, building it runs no simulation. Use it to see the
  waveform that a figure was read of, a Monte Carlo sample's cycles, every
  condition's figures side by side, or where the circuit sits: the operating
  point that every simulation keeps, with each device's quantities.
- **What sign-off simulated of an activity of the spec**, out of the block's
  electromigration pool, with every net inside the block and the current into
  each device's terminal. It plans and solves nothing either
  ([A query of an activity](#a-query-of-an-activity)).
- **A pool of the look's own**, `simulate = [...]`, for a question that the spec
  doesn't ask: a condition that no test runs, one sample of a population, a net
  inside the block that no type saves, the current into a device's terminal, or
  another instance of a measurement. A session whose whole request the block's
  check simulated too is answered by a cache
  ([A query of the look's own](#a-query-of-the-looks-own)).

A look reads and tables what was simulated. It doesn't measure: whatever reads
along a waveform's axis, a crossing, a settling time or an integral, is a script
on the table ([Reading the tables](#reading-the-tables)) or a measurement type
([measurement_types.md](measurement_types.md)). It doesn't run a session again
either: to perturb a session's deck, its options, its netlist or its analyses,
run the deck by hand
([simulations.md](simulations.md#running-a-sessions-deck-by-hand)), from the
digest in `plots.arrow`'s `session` column. To learn what the extracted wiring
does to a figure needs no deck
([Which wiring changes a figure](#which-wiring-changes-a-figure)).

## Quick start

Write a look of the StrongARM in a package of your own, here
`scratch/looks/strongarm/slow.look`:

<!-- example: slow.look -->

```python
look(
    queries = {
        "slow": query(
            test = "decisions",
            where = corners("ss") * temperatures(125) * sweep("common_mode", q("0.8 1")),
            columns = [v(net("clk")), v(net("outp")), v(net("outn"))],
            doc = """
                The decisions at ss, 125 degC and a common mode of 0.8 of the supply, as the check
                simulated them.
            """,
        ),
    },
)
```

and its target, in `scratch/looks/strongarm/BUILD.bazel`:

```starlark
load("@ledare//ledare/spec/look:look.bzl", "ledare_look")

ledare_look(
    name = "slow",
    src = "slow.look",
    block = "//blocks/strongarm",
    pdk = "gf180mcuD",
    reads = ["spec"],
)
```

Then check it, build it and read it:

```sh
# The file's names, conditions and columns against the bench, the spec, the
# PDK and the first planning round of the block's pool, before anything
# simulates. Not `manual`: a wildcard test runs it.
bazel test //scratch/looks/strongarm:slow_check

# The tables, a directory, bazel-bin/scratch/looks/strongarm/slow/. With the
# block's spec check built, this runs no simulation.
timeout -k 60 -s INT 3600 bazel build //scratch/looks/strongarm:slow

# Each call and its status, read with PyArrow. One command builds the tables
# and reads them.
bazel run //scratch/looks/strongarm:slow_python -- -c '
import sys
from ledare.spec.look.tables import open_tables

tables = open_tables(sys.argv[1])
print(tables.calls.select(["call", "corner", "temperature", "common_mode", "status"]))
'
```

The look has one call, `decisions/11/cycles/0`, the test's condition at ss, 125
°C and a common mode of 0.8, `measured`. `figures.arrow` has the 48 fields of
its result, each cycle's `cycles[k].decision_time` among them, and its transient
is a table of its own, `plots/0.arrow`: `time`, `v(clk)`, `v(outp)` and
`v(outn)`, every one of the 1,668 rows that the solver stored, from 0 to 20 ns.

## The file

A look is written in the spec's format ([bench_format.md](bench_format.md)): the
same syntax, formulas at the top, the condition words, `bench()`, `r()`, `p()`,
`condition()`, `doc`, comments, canonical text and checker. Its root word is
`look(...)`, whose one keyword, `queries`, is a dict from each query's name to a
`query(...)`. `//:format` and a project's `ledare_format` format `.look` files
as they do benches and specs.

A query states one source and may state the rest, in this order, which the
canonical text keeps:

| Word | Says |
| -- | -- |
| `test = "decisions"` | The source: a test of the block's spec, as the spec keys it. |
| `activity = "positive_at_0_8_of_supply"` | Or the source: an activity of the block's spec, as the spec keys it ([A query of an activity](#a-query-of-an-activity)). |
| `simulate = [bench().decisions]` | Or the source: the bench's instances that a pool of the look's own plans ([A query of the look's own](#a-query-of-the-looks-own)). |
| `where = corners("ss")` | Of a test's or an activity's query, which of its calls are exported. It chooses, and plans nothing. Without it, every call. |
| `conditions = corners("ss")` | Of a query that simulates, where its pool plans its calls, as a test's conditions are written. Without it, the nominal condition. |
| `measure = "cycles"` | Of a test's query, one of the test's measures, by the label that the test gives it. Without it, each. |
| `columns = [v(net("outp")), vod := ...]` | What each exported plot's table holds: terms, and columns computed of them ([Columns](#columns)). Without it, no plot's table. |
| `window = (start, stop)` | The range of a transient's time or an AC analysis's frequency that a plot's table keeps. |
| `keep_bias_point = True` | The operating point that each simulation kept, in place of its analyses' plots ([The bias point](#the-bias-point)). |
| `seeds = [17]` | Which samples of each Monte Carlo population are kept: of a test's query exported, of a query that simulates planned. An activity's calls are of none. |
| `named = ["fine scan"]` | Which simulations' plots are exported, by the names that their measurement types gave them ([Names](#names)). It chooses, and plans nothing. An activity's simulations have none. |
| `doc = "..."` | The question that the query answers. |

A look's words, `look`, `query`, `v`, `i`, `phase`, `real` and `imag` among
them, are refused in a bench and a spec. A spec still refuses a test with no
expectations: a question without a limit is a look's.

### Which tests

A test's query reads the spec's pool that the block's spec check builds: the
schematic's, or the extracted netlist's where the target says
`postlayout = True`. It can read a test that that pool runs:

- **Before layout, not a test that needs the drawn layout**, which the pool
  leaves to the check after layout. The StrongARM's `gradient` is one:

  ```text
  query gradient reads test gradient, which the block's pool before layout leaves to its check after
  layout, as it measures cases under the gradients across the die, which shift each finger by its
  place in the drawn cell: read it after layout, with postlayout = True
  ```

- **Not a test that the block's `unsimulated` leaves out**, nor, of a sweep's
  variant, one that the sweep's `tests` don't name.

### Where

`where` is written as a test's conditions are, and chooses among the calls that
the pool ran.

- **A call is exported where its condition agrees with one of `where`'s, on each
  axis that `where` names.** `corners("ss") * temperatures(125)` names a corner
  and a temperature, so it exports both of the StrongARM's common modes at ss
  and 125 °C. A block's own axis is matched in either's unit:
  `sweep("common_mode", q("0.8 1"))`.

- **Each product of a sum chooses by its own axes.**
  `corners("ss") + temperatures(125)` exports each call at ss, at any
  temperature, and each at 125 °C, at any corner.

- **It is matched against the test's conditions as the spec writes them**, not
  against what a call simulated at. They differ where a measure's instance
  states `at = pvt(...)`: a test at ss whose measure states
  `at = pvt(corner = "tt", ...)` is found by `corners("ss")`, and `calls.arrow`
  gives both.

- **The conditions are resolved as the check resolves them**, from the bench,
  the spec and the PDK's conditions, its sign-off voltage limits among them,
  whose cap on a supply can drop or merge conditions.

- **A condition of `where` that matches no call is an error**, so that a look
  can't come back empty by a misspelling:

  ```text
  query warm's where chooses 27 degC, at which test decisions has no call: a condition of where's
  that matches no call is refused, so that a look can't come back empty by a misspelling
  ```

- **A test without conditions runs at one condition, the nominal one**, which
  any `where` misses: leave `where` out. It may still have many calls there, one
  for each sample of a population: the StrongARM's `offset` has 30, all at the
  nominal condition.

  ```text
  query nothing's where chooses by corner, which test offset's conditions don't state, as where is
  matched against them: they state none, and it runs at one condition, the nominal one, which no
  where matches
  ```

### A call's id

Each call is named by the runner's id, `<test>/<index>/<measure>/<sample>`, as
`decisions/11/cycles/0`. A test has a condition for each place in its full list
of conditions, the nominal one alone where it states none, and a call for each
condition, measure and member of the measure's population there:

- **The index** is the condition's place in the test's full list, from 0, also
  in a post-layout pool that runs a subset of the list.
- **The last part** is the call's place in its measure's population, from 0: a
  Monte Carlo sample's, so that seed *k* is `/<k-1>`, or a gradient's case's. It
  is 0 of a measure of no population.

So you can't easily predict an id from the file: build `<name>_plan`, which
lists each call's id and condition and solves nothing
([The target](#the-target)). A query that simulates names its calls alike, by
the query: `<query>/<index>/<measure>/<sample>`
([A query of the look's own](#a-query-of-the-looks-own)).

### Seeds

`seeds = [17]` keeps those samples of each Monte Carlo population. Seeds count
from 1, as a check's do, and a call's id counts its samples from 0: seed *k* is
sample index *k*−1, so seed 17 is `offset/0/offsets/16`, whose `seed` column is
17\. It isn't `monte_carlo`'s `samples`, which is a count, and it filters nothing
else: a call of no population is kept, and a gradient's cases aren't seeds. A
seed that no call has is an error. Of a query that simulates, `seeds` choose the
samples that are planned
([A query of the look's own](#a-query-of-the-looks-own)). A sample's session is
its PDK's chunk of seeds whichever seeds are kept, so `seeds = [1]` of a matched
baseline, `only = []`, plans one call at each condition but runs the chunk that
holds seed 1. One baseline at `seeds = [1]` serves every seed only where no
parameter of the call reads the sample's number, `condition().sample`: neither
the bench's fixture's and measurement's parameters nor those that the look gives
itself, with `altered(...)` or an instance written whole. Where one does, each
seed's baseline differs, so keep every seed.

### Names

A measurement type may name the simulations that it plans
([measurement_types.md](measurement_types.md#a-type)): the StrongARM's
`decision_threshold` names its search's scans `"coarse scan"`, `"fine scan"`,
`"lower end's scan"` and `"upper end's scan"`, and the current DAC's transfer
names each operating point by its code, `"code 7"`. `named = ["fine scan"]`
keeps the plots of the simulations that their types named so, in any kind of
query, and `plots.arrow`'s `name` column holds each plot's simulation's name, or
null where its type gave none. A plot without a name is known by its place, its
`stage` and its `simulation`.

- **It chooses what is exported, and plans nothing.** A call's measure plans
  every simulation that its type plans, and a query that simulates plans them
  all as well.
- **A call keeps its row whatever the names keep of its plots**: its row of
  `calls.arrow` and its figures stay, and a call of whose simulations the names
  keep none has no row of `plots.arrow`.
- **A name that no simulation of the query's calls has is an error**, refused by
  the name, with the names that their types gave. `<name>_check` holds the names
  against the first stage's simulations where it plans the first round, and
  refuses one that none has where every call that the query exports is in that
  round and no call's type searches. Otherwise the names are held when the
  tables are built: a name that only a later stage of a search may have, as
  `"fine scan"`, and a name of a query whose calls the round doesn't plan, as a
  query after layout of a test that the round before layout leaves to the check
  after layout ([The check](#the-check)).
- **With `keep_bias_point = True`**, the names choose which simulations'
  captures are exported, and their devices.
- **An activity's simulations have no names**, so a query of an activity takes
  no `named`.

## A query of the look's own

`simulate = [...]` plans calls in a pool of the look's own, for what the block's
pools don't hold. Its target states `plans = True` ([The target](#the-target)).
A look of the StrongARM's decisions at a temperature that its check doesn't run,
and of one Monte Carlo sample of its offset:

<!-- example: own.look -->

```python
look(
    queries = {
        "warm": query(
            simulate = [bench().decisions],
            conditions = corners("ss") * temperatures(85) * sweep("common_mode", q("0.8 1")),
            columns = [v(net("clk")), v(net("outp")), v(net("outn"))],
            doc = """
                The decisions at ss, 85 degC and a common mode of 0.8 of the supply, a temperature
                that the check's test decisions doesn't run.
            """,
        ),
        "sample_17": query(
            simulate = [offsets := monte_carlo(bench().offset, samples = 30)],
            columns = [v(net("inp")), v(net("inn")), v(net("outp")), v(net("outn"))],
            seeds = [17],
            doc = "Monte Carlo sample 17 of the offset's 30, the only one that the pool plans.",
        ),
    },
)
```

```starlark
ledare_look(
    name = "own",
    src = "own.look",
    block = "//blocks/strongarm",
    pdk = "gf180mcuD",
    plans = True,
)
```

- **A measure is an instance of the bench**, `bench().decisions`, named by its
  name there, or a population of one,
  `monte_carlo(bench().offset, samples = 30)`, named by its label, or an
  instance of the look's own
  ([An instance of the look's own](#an-instance-of-the-looks-own)). Its type
  plans it as it plans the check's calls. The query takes its measure from the
  bench, so no test needs to measure the instance; the block still needs a spec
  that checks, which the pool's planning reads and checks before it plans the
  query, as a check's does.

- **`conditions` are planned**, written as a test's are; without them the query
  runs at the nominal condition. They sweep each axis of the block's own that
  the measures read: `decisions` reads `common_mode`, so `warm` states it.

- **`only` and `without` say which devices vary.** After `samples`,
  `monte_carlo(bench().offset, samples = 30, only = [part("DUT/M1"), part("DUT/M2")])`
  deals mismatch to the devices at or under those paths alone, and
  `without = [part("DUT/XC")]` to every device but those. `only = []` deals none
  on the mismatch models, the matched baseline. Without either, every device
  varies, as in the check's samples. A part is named by its path from the
  testbench: `DUT/M1` is a device of the block, `DUT/XC` a placed child and
  every device under it, `DUT/XC/M1` a device of the child, and a fixture's
  devices are under their element, `XDRIVER/M1`. Each device that varies draws
  at each seed what the check's sample of that seed deals it, so the queries
  pair seed for seed.

  The reader sorts the paths and refuses both keywords together, `without = []`
  (which says what leaving it out says), a path given twice, a path under
  another of the same list, and anything but a `part(...)`. `<name>_check` holds
  that much. A path that names nothing in the testbench, and `only` that selects
  no device that varies, are refused when the pool compiles, as `<name>_plan`
  and the tables build it. After layout, a mask must take or leave the whole of
  each pool of an extracted block's passives or diodes. A spec's
  `monte_carlo(...)` takes neither keyword.

- **`seeds` choose the samples that are planned.** `sample_17` plans one call of
  the 30, of `offset`'s one transient. A kept sample of a search, as of the
  StrongARM's `threshold`, is planned with every stage of its search. A sample
  that `seeds` leave out is neither planned nor in the tables, and a seed that
  no population of the query has is refused before anything plans.

- **A call's id is `<query>/<index>/<measure>/<sample>`**, as a test's: the
  index is the condition's place in the query's conditions, and the last part
  the sample's place in its whole population, so `sample_17`'s call is
  `sample_17/0/offsets/16` and `warm`'s is `warm/0/decisions/0`.

- **Its columns read the fixture's nets and sources, and any net inside the
  block**: one that the type doesn't probe, the look saves
  ([A net that the type doesn't probe](#a-net-that-the-type-doesnt-probe)).

- **A search needs its stages.** The target's `simulation_stages` is the pool's,
  1 unless a measure's type searches, then what its searches need: the
  StrongARM's `threshold`, a `decision_threshold`, needs 3, though the block's
  own pools plan in 4. Too few is refused when the pool plans, by the call, in
  `<name>_check` where it plans the pool's first round
  ([The check](#the-check)):

  ```text
  one/0/thresholds: decision_threshold requires 3 stages; BUILD allocates 1
  ```

  A search of which `seeds` keep no sample plans nothing and needs no stage.

`<name>_plan` lists each query's calls, as of a test's query, and then each
session of the pool's first round, by its request's digest, and whether the
first round of the block's spec pool of the same netlist holds a session of the
same digest and set of models (the digests shortened here):

```text
the look's own pool of the schematic netlist, stage 0: 2 sessions, 1 of them in the block's check's
first round too, by its digest and set of models; a search's later stages are not yet planned
  session 3b04b503… (mismatch), of call sample_17/0/offsets/16: in the block's check's first round too
  session d9d7ba89… (ordinary), of call warm/0/decisions/0: not in the block's check's first round
```

That is what the listing knows. Whether a build solves a session is the cache's
to say: where the build maps paths, as the project template's `.bazelrc` does, a
session is keyed by its request, so any build's session of the same request, the
check's or an earlier look's, is a disk or remote cache's hit while the cache
holds it ([What a look builds](#what-a-look-builds)). Built after the block's
check, the first build of this look solved `warm`'s transient at 85 °C, which no
build had, and read `sample_17`'s from the cache. A Monte Carlo sample's session
is its PDK's chunk of seeds, the check's chunk that holds seed 17, whichever
samples are planned.

### A net that the type doesn't probe

A column of a net inside the block that the measure's type doesn't probe saves
it. The StrongARM's `comparator_cycles` probes no net inside the block:

<!-- example: tail.look -->

```python
look(
    queries = {
        "tail": query(
            simulate = [bench().decisions],
            conditions = corners("ss") * temperatures(125) * sweep("common_mode", q("0.8 1")),
            columns = [v(net("clk")), v(net("outp")), v(net("outn")), v(net("DUT/tail"))],
            doc = """
                What the tail did in the decisions at ss, 125 degC and a common mode of 0.8 of the
                supply. The decisions' type doesn't probe it, so the look saves it.
            """,
        ),
    },
)
```

- **A column saves each net inside the block that it reads**: a bare term, or a
  term that a computed column reads, itself or through a formula,
  `drop := v(net("outp")) - v(net("DUT/tail"))`
  ([Computed columns](#computed-columns)). The nets are saved in one order,
  whatever the columns', so reordering them solves nothing.

- **Each of the query's calls' simulations saves it**, in every stage of a
  search, beside the type's probes and apart from them. The type is given what
  it is given without the save, so its figures are what they were: this call's
  are the check's of the same call, `decisions/11/cycles/0`, to the bit, and so
  are the fixture's vectors that both plots hold.

- **A saved net is in the deck**: a save of a vector that the type doesn't
  already save makes the session another than the check's, and a build solves it
  once. A save that names a vector the type already saves, by another path to
  the same node, adds a binding and no vector, and leaves the request as it is.
  `<name>_plan` lists the save beside the probes, and the session as one that
  the check doesn't plan (the digest shortened):

  ```text
        simulation 0: tran to 2e-08 s in steps of 1.25e-11 s; probes none; the look saves DUT/tail
  the look's own pool of the schematic netlist, stage 0: 1 session, 0 of them in the block's check's
  first round too, by its digest and set of models; a search's later stages are not yet planned
    session 566bbf62… (ordinary), of call tail/0/decisions/0: not in the block's check's first round
  ```

  Built after the block's check, building this look solved that one transient
  and nothing else.

- **A net that the type probes is read of its probe**, and saved no more.

- **A query of the bias point saves nothing**: the capture holds the block's
  nets ([The bias point](#the-bias-point)).

- **`extracted_net` names a net that only the extracted circuit has**, a piece
  of a wire, `v(extracted_net("DUT/opb.t3"))`, or a net inside a placed block by
  its flat name, `v(extracted_net("DUT/XX1.mid"))`. A look reads one after
  layout, or of a variant that simulates its
  [children's extracted netlists](writing_a_block.md#variants), and a change of
  the layout can remove it. A path that the schematic names is refused with the
  `net`, `term` or `port` to write. `<name>_check` can't tell whether the
  extraction has the net and names it as left to the tables; one that it lacks
  fails the build of the look's pool, which the tables build. A query of the
  bias point reads one only where its capture binds that name, as a type's probe
  or a look's save of it does ([The bias point](#the-bias-point)).

- **A device's terminal's or an instance's port's voltage**,
  `v(term("DUT/M1.g"))`, is read where it is named, not saved: each of the
  query's calls' simulations reads it, as a probe of the path would, and
  `<name>_plan` lists it as `reads DUT/M1.g` beside the probes
  ([A terminal's or a port's voltage](bench_format.md#a-terminals-or-a-ports-voltage)).

- **A device's terminal current**, `i(term("DUT/M1.d"))`, is read from meters
  that the look adds
  ([A device's terminal current](#a-devices-terminal-current)).

### A device's terminal current

A column of the current into a device's terminal, `i(term("DUT/M1.d"))`, meters
the terminal:

<!-- example: metered.look -->

```python
look(
    queries = {
        "input": query(
            simulate = [bench().decisions],
            conditions = corners("ss") * temperatures(125) * sweep("common_mode", q("0.8 1")),
            columns = [
                v(net("clk")),
                i(term("DUT/M1.d")),
                i(term("DUT/M1.g")),
                i(term("DUT/M1.s")),
                v(net("DUT/tail")),
            ],
            doc = """
                The currents into M1's drain, gate and source in the decisions at ss, 125 degC and a
                common mode of 0.8 of the supply, each read from meters of 0 V that the look adds,
                and the tail, where M1's source sits.
            """,
        ),
    },
)
```

- **The path is the device's and the terminal's**: the instances that hold the
  device, joined by a slash, then the device's name and the terminal's, joined
  by a dot, `DUT/X1/M3.g`. A look meters a MOSFET's `d`, `g`, `s` and `b`, a PDK
  resistor's `a`, `b` and `body`, and a PDK capacitor's `a` and `b`; any other
  device's terminal is refused when the pool plans, before layout and after it,
  as `<name>_check` shows of the schematic. `v(term("DUT/M1.d"))` is the voltage
  at the same terminal ([Columns](#columns)).

- **A meter is a source of 0 V in the testbench.** The deck moves each pin of a
  card that makes up the terminal onto a node of its own and joins it to the
  node that it was on through the source, whose current is the current into the
  pin. The column is the sum of the terminal's meters' currents, complex in an
  AC analysis. Its sign is the current into the terminal, as an activity's query
  reads it: the current into an NMOS's drain is positive while it conducts.

- **Before layout a device has one meter of each terminal**, for its fingers and
  units together. **After layout a MOSFET's terminal is every finger's** that
  the extracted block's places name: a gate and a body by their place in the
  finger's card, a drain and a source by the net that the end of the finger's
  channel is on, as an extraction swaps some fingers' drain and source. The
  build of the look's pool fails, naming the path and the reason, of a device
  that no place names, of a finger that two places name, of a finger whose nets
  don't match the device's, and of the drain or the source of a device whose
  drain and source share a net, which no finger's nets tell apart; its gate and
  body are metered as any device's. That the places name every finger of a
  device is checked where they are made from the block's extraction; the build
  meters the fingers that they name. **After layout a PDK resistor's or
  capacitor's terminal is every card's** of its key: of a device that its key's
  cell, size and nets give alone, each card of the key; of devices that share
  their key, as passives in parallel do, the cards whose places, the strips and
  plates of the drawn cells that hold them, give them to it. A resistor's end is
  taken by the net that the card's end is on, either way round, its body and a
  capacitor's plate by their place in the card. The build fails, naming the path
  and the reason, of either end of a resistor whose two ends share a net, which
  no card's nets tell apart (its body is metered as any resistor's), of a device
  of a shared key of which a card stands in no strip or plate of theirs, naming
  the card, and of a device whose cards aren't its units.

- **Each of the query's calls' simulations meters it**, in every stage of a
  search, beside the type's probes, so the type reads what it reads without the
  meter. The terminals are metered in one order, whatever the columns', so
  reordering them solves nothing.

- **A metered deck is a session of its own.** It never shares the check's
  session, and its operating points and AC analyses merge only with those of the
  same meters. `<name>_plan` lists the meters beside the probes and a look's
  saves:

  ```text
        simulation 0: tran to 2e-08 s in steps of 1.25e-11 s; probes none; the look saves DUT/tail; the look meters DUT/M1.d, DUT/M1.g, DUT/M1.s
  ```

- **A metered transient solves on SPARSE**, and so does the operating point kept
  after it; its other analyses keep their solver. A net whose every terminal is
  metered joins meters alone, and the sum of their currents is what KLU, the
  default solver, doesn't hold to its tolerance. On an extracted netlist SPARSE
  is the dearer: the resistor preamplifier's extracted recovery transient,
  metered at its tail source's 16 fingers, took 2.13 s, where the unmetered one
  took 1.72 s.

- **A metered query's figures can differ from the check's**, by little: a meter
  changes the circuit's matrix, and a transient its solver, so its time steps
  differ. A NAND's delays moved by under 3 fs of 104 ps, and a preamplifier's
  least and greatest voltages by up to 1.1 µV. The look's `figures.arrow` holds
  what the type extracted from the look's own pool. A query that saves nets and
  meters none gives the check's figures to the bit.

- **A probe or a saved net that a meter carries up keeps its name.** A meter
  carries the node that a terminal was on up to the testbench, through ports of
  the modules on its way: `v(net("DUT/tail"))` above is the tail that M1's
  source sits on. The type's probe of such a node, and the look's save of it,
  read it there under their own names.

- **A query of the look's own of the bias point refuses a terminal's current**,
  as it plans no meter: a meter can carry an internal node of the block, the one
  that its terminal was on, up to the testbench, out of the block's nets by
  which a query of the bias point finds its terms, so the capture of a metered
  deck could lack them. A terminal on a port of the block carries nothing up, as
  the port's net is the testbench's already. An activity's query of the bias
  point reads the meters' currents that its pool publishes. A noise analysis's
  plots have no table, as of any term ([Which plots](#which-plots)).

### An instance of the look's own

A measure may be the bench's instance with some parameters replaced, or an
instance that the look writes whole, each with a label:

<!-- example: altered.look -->

```python
large = 10 * r().smallest_input

look(
    queries = {
        "late": query(
            simulate = [
                late_large := altered(
                    bench().decisions,
                    testbench(clkb_delay = q("100 ps")),
                    differences = [large, -large],
                    at = pvt(corner = "ss"),
                ),
            ],
            conditions = temperatures(125) * sweep("common_mode", q("0.8 1")),
            columns = [v(net("clk")), v(net("outp")), v(net("outn"))],
            doc = """
                The decisions of two cycles of ten times the smallest input, with clkb 100 ps late,
                at ss: the bench's instance with those parameters replaced.
            """,
        ),
        "low": query(
            simulate = [
                low := comparator_cycles(
                    testbench(
                        bench().clocked,
                        difference = q("0 V"),
                        common_mode = 0.3 * condition().vdd,
                        clkb_delay = q("0 s"),
                    ),
                    positive_source = source("VINP"),
                    negative_source = source("VINN"),
                    positive_input = net("inp"),
                    negative_input = net("inn"),
                    positive_output = net("outp"),
                    negative_output = net("outn"),
                    supply = source("VDD"),
                    clock = source("VCLK"),
                    other_clocks = [source("VCLKB")],
                    differences = [large],
                    commit_fraction = 0.1,
                ),
            ],
            columns = [v(net("clk")), v(net("outp")), v(net("outn"))],
            doc = "One cycle at a common mode of 0.3 of the supply, by an instance written whole.",
        ),
    },
)
```

- **`altered(bench().<name>, ...)` replaces some parameters of the bench's
  instance**: each keyword one of its type's, `at = pvt(...)` its condition of
  its own, and `testbench(...)`, written without a fixture, parameters of its
  own fixture. Each is typed as the bench's is. The rest is the bench's
  instance's. `monte_carlo(altered(...), samples = 30)` is a population of it.

- **An instance written whole** is written as a bench writes one, of a type that
  the block's verification names, its fixture the bench's, `bench().clocked`,
  inside `testbench(...)` or alone.

- **What the look writes reads the look's formulas**, `large` here, at the
  call's condition, and what the instance keeps reads the bench's. `late` keeps
  the bench's `common_mode = decided_common_mode`, which reads
  `condition()["common_mode"]`, so its conditions sweep `common_mode`; `low`
  writes its own and sweeps none.

- **`at = pvt(...)` moves the condition that the call simulates at**, which
  `calls.arrow` and `<name>_plan` give beside the condition as written; an
  explicit `supply` above the PDK's voltage cap is lowered to that cap, just as
  a test's or query's `supplies(...)` are:

  ```text
    call late/0/late_large/0
      as written: corner tt, passive corner tt, 125 degC, supply 1 of the nominal, common_mode 0.8 1
      as simulated: corner ss, passive corner tt, 125 degC, supply 1 of the nominal, common_mode 0.8 1
  ```

- **An instance that measures as the bench's does plans the check's
  simulation**: one altered only to move its condition onto one that the check
  runs, or one written whole as the bench writes it. It shares the check's
  session where the session's whole request is the same, the members merged into
  it included, which isn't always so
  ([What a look builds](#what-a-look-builds)); `<name>_plan` says of each
  first-round session whether the check's first round has one of its digest and
  set of models. A search's later stages are planned once the first has run, so
  the plan says nothing of them.

## A query of an activity

`activity = "<name>"` reads what sign-off simulated of an activity of the
block's spec ([bench_format.md](bench_format.md)), out of the block's
electromigration pool, which simulates each activity once at each condition of
the block's use, with each device's terminals metered. Its target states
`reads = ["electromigration"]`. A look of the StrongARM's heaviest activity:

<!-- example: activity.look -->

```python
look(
    queries = {
        "heaviest": query(
            activity = "positive_at_0_8_of_supply",
            where = corners("ff") * supplies(1.1),
            columns = [v(net("outp")), v(net("DUT/tail")), i(term("DUT/M1.d"))],
            doc = """
                What sign-off simulated of the activity that draws the most, at ff and the highest
                supply: an output, the tail inside the block and the current into M1's drain.
            """,
        ),
    },
)
```

```starlark
ledare_look(
    name = "activity",
    src = "activity.look",
    block = "//blocks/strongarm",
    pdk = "gf180mcuD",
    reads = ["electromigration"],
)
```

- **Its calls are the use's conditions, not the spec's tests'**: each MOSFET
  corner, passive corner and supply of the block's use, at the one temperature
  of its lifetime. The StrongARM's on gf180mcuD are five corners, five passive
  corners and supplies of 0.9, 1 and 1.1 of the nominal, at 125 °C: 75 calls of
  each activity.

- **`where` chooses among them** as among a test's calls, each product of a sum
  by its own axes. It names no axis of the block's own, which the use's
  conditions don't have, and a condition of it that matches no call is refused,
  naming the use's values:

  ```text
  query heaviest's where chooses 27 degC, at which activity positive_at_0_8_of_supply has no call:
  its calls are at its block's use's conditions, temperature 125 degC, and a condition of where's
  that matches no call is refused, so that a look can't come back empty by a misspelling
  ```

  The conditions are the pool's own outputs, so `<name>_check` can't prove
  `where`: building the tables or `<name>_plan` refuses it.

- **A call's id is `<activity>/<index>`**, the index its condition's place among
  the pool's conditions of the activity, from 0: here
  `positive_at_0_8_of_supply/17`, `/20`, `/23`, `/26` and `/29`. A change to the
  use moves it, so compare across changes by the activity and the condition.

- **Conditions that differ only in their passive corner share one simulation**,
  where no passive device's corner changes the circuit, as of the StrongARM,
  which has none. Each condition has its row of `calls.arrow`, its passive
  corner as written and its simulation's as simulated, and their plots name one
  file: here five calls, of passive corners `tt`, `ll`, `hh`, `hl` and `lh`,
  simulated at `tt`, and one plot.

- **Its circuit is the one that sign-off simulates**: of a block with a layout,
  the extracted netlist, with as much of its wiring as the block's
  [`pex`](writing_a_block.md#how-much-of-the-wiring-a-simulation-has) says, and
  of one without, the schematic. Its calls' `netlist` says which, `extracted` or
  `schematic`. `postlayout` changes nothing of an activity's query, and a look
  whose queries are all activities' refuses `postlayout = True`. A query names
  what it reads as the schematic does, in either.

- **After layout, a device's terminal is that of its fingers or units
  together**: `i(term("DUT/M1.d"))` is their currents' sum, and
  `v(term("DUT/M1.d"))` the mean of their voltages, which the wiring sets apart.
  `v(net("DUT/tail"))` is the voltage where the extraction names the net. The
  currents into the terminals on a net inside the block sum to what charges the
  net's wiring, which no terminal carries.

- **It reads more than a test's.** Sign-off places the block's devices flat in
  the activity's testbench: for a laid-out block it meters every device's
  terminals with 0 V sources, whereas for a layout-less target's circuit-only
  pool it meters only PDK resistors (so MOSFET, capacitor and diode terminal
  currents are published only for laid-out blocks; use a metered query on a test
  to read them without a layout). `v(net("DUT/X1/mid"))` reads any net that the
  block's devices connect, and `i(term("DUT/M1.d"))` reads the current into a
  metered device's terminal, from its net, as `<name>_check` finds the path on
  the schematic: positive into an NMOS's drain while it conducts.
  `v(term("DUT/M1.g"))` reads the voltage at a device's terminal, and
  `v(port("DUT/X1.out"))` at an instance's port, the net that it is on: the
  StrongARM's `DUT/M1.d` is M1's drain by either word, `v` its net and `i` the
  current into it. A body and a diode's other side are refused by
  `<name>_check`. A port of the block is the fixture's net, `v(net("outp"))`, as
  for a test. A path that the pool doesn't save is refused when the tables are
  written, by its name.

- **Its plot is its transient's, stored from before its last period**: from two
  of its greatest steps before the period's start, the transient's `stop` less
  its `period`, or whole where the compiler can't be sure of what ngspice
  stores. Its time is the transient's own, from 0, and so is a window's, where
  sign-off's reports count from the period's start. Here the plot is 421 rows
  from 4.98125 ns to 10 ns, the period starting at 5 ns. A window that the
  stored plot doesn't reach is refused, with the range that it stored.

- **It has no figures**, as what sign-off reads of it is in its report, and no
  seeds or measures, which `<name>_check` refuses.

- **Its columns may be computed** ([Computed columns](#computed-columns)), of
  its transient's rows, which are real, so no complex value arises. A column
  reads the condition that its stored entry simulated, `calls.arrow`'s
  `simulated_*`, and of the block's own axes none, which the use's conditions
  don't state: `<name>_check` refuses a column or a window that reads one,
  itself or through a formula, as `mode = condition()["common_mode"]`, which a
  look that queries a test of the axis types. The conditions that share a stored
  entry share one table where their columns read the same values: a column of
  `condition().vdd` has one of each supply.

- **`keep_bias_point = True`** reads the operating point that its simulation's
  session kept ([The bias point](#the-bias-point)), its terms found as its
  plot's are. Its devices are named by their cards in the metered testbench,
  `METERED0` onwards.

- **Where the PDK doesn't list the electromigration check**, the pool is empty,
  and a look that reads it fails to build, saying so.

`<name>_plan` lists each call with its stored entry, the simulation that the
pool stores of it, and the calls of the query that share it:

```text
query heaviest: activity positive_at_0_8_of_supply, the electromigration pool of the extracted
netlist, 5 calls
  call positive_at_0_8_of_supply/17
    as written: corner ff, passive corner tt, 125 degC, supply 1.1 of the nominal
    as simulated: corner ff, passive corner tt, 125 degC, supply 1.1 of the nominal
    stored entry: bench/34, which positive_at_0_8_of_supply/20, positive_at_0_8_of_supply/23,
    positive_at_0_8_of_supply/26 and positive_at_0_8_of_supply/29 share
    stage 0: 1 simulation
      simulation 0: tran to 1e-08 s in steps of 1.25e-11 s, read from 5e-09 s
```

It reads the pool's first planning round, which solves nothing, and which reads
the extraction of a block with a layout: building `<name>_plan` draws and
extracts the layout where it isn't built. Where the block's `pex` reduced the
wiring, the listing says first how far.

## Columns

A column is an expression over the vectors of one plot, evaluated row by row: a
**bare term**, one vector of a plot as ngspice saved it, or a column
**computed** of terms, which a label names
([Computed columns](#computed-columns)). `v` reads a voltage and `i` a current,
each of a [reference](schematic_scripts.md#references), which says what kind of
thing the name in it is of.

- **`v(net("outp"))`** is a net's voltage, and **`i(source("VDD"))`** a voltage
  source's current, each of the fixture by its name. The fixture's ground is
  refused: it is 0 V by definition, and no simulation saves it.
- **`v(net("DUT/tail"))`** is a net inside the block under test, by its path in
  the schematic: the instances from the fixture's, `DUT`, down, then the net,
  each joined by a slash, so `v(net("DUT/X1/mid"))` is net `mid` of the block's
  instance `X1`.
- **`v(term("DUT/M1.g"))`** is the voltage at a device's terminal, and
  `v(port("DUT/X1.out"))` at an instance's port, as a probe of the path reads it
  ([A terminal's or a port's voltage](bench_format.md#a-terminals-or-a-ports-voltage)):
  a query that simulates reads it, a test's query where the measure's type
  probes it and an activity's query at the net that it is on; no query of the
  bias point but an activity's reads one, as the capture holds the block's nets
  alone. Where the schematic has a net named `M1.d` beside M1's drain,
  `v(net("DUT/M1.d"))` is refused: the path reads the drain. A terminal's
  current, `i(term("DUT/M1.d"))`, is a column of a query that simulates
  ([A device's terminal current](#a-devices-terminal-current)) and of an
  activity's query ([A query of an activity](#a-query-of-an-activity)), never of
  a test's, whose pool meters nothing.
- **`v(extracted_net("DUT/opb.t3"))`** is a net that only the extracted circuit
  names
  ([A net that the type doesn't probe](#a-net-that-the-type-doesnt-probe)).
- **A term is the vector as ngspice saved it.** A source's current is the
  current into its positive terminal, so a supply's is negative while it sources
  ([simulations.md](simulations.md#what-every-simulation-keeps-of-its-operating-point)):
  the power that the StrongARM draws is `-v(net("vdd")) * i(source("VDD"))`.

A test's query reads what its pool saved: the fixture's nets and sources, and
the nets inside the block that the measure's type probes. A net inside the block
that the type doesn't probe is refused by `<name>_check`. The StrongARM's
`comparator_cycles` probes none:

```text
query tail: call decisions/10/cycles/0's simulation 0 of stage 0 saves no v(DUT/tail): its type
probes none; a query that simulates saves it: query the test's measure with simulate
```

A query that simulates saves it, whether a column reads it as a bare term or
computes of it, itself or through a formula
([A net that the type doesn't probe](#a-net-that-the-type-doesnt-probe)), and a
query of the bias point reads it of the capture
([The bias point](#the-bias-point)).

A bare term's column is named by its term, without the kind: `v(outp)`,
`v(DUT/tail)`, `i(VDD)`. A computed column is named by its label. A complex
vector of an AC plot is two columns, its real and its imaginary parts,
`real(v(out))` and `imag(v(out))`, as a simulated plot writes one. Two columns
of one name are refused.

### Computed columns

A label names a column computed of a plot's terms, `vod := ...`:

<!-- example: computed.look -->

```python
period = r().clock_period

look(
    queries = {
        "computed": query(
            test = "decisions",
            where = corners("ss") * temperatures(125) * sweep("common_mode", q("0.8 1")),
            columns = [
                v(net("clk")),
                vod := v(net("outp")) - v(net("outn")),
                power := -v(net("vdd")) * i(source("VDD")),
                milliwatts := to(power, "mW"),
            ],
            window = (period, 2 * period),
            doc = """
                The second clock period of those decisions: the outputs' difference and the power
                drawn from the supply, computed of each row.
            """,
        ),
    },
)
```

Its plot's table has `time`, `v(clk)`, `vod` in V, `power` in `V*A` and
`milliwatts` in mW, each of the 419 rows from 5 ns to 10 ns. `power` peaks at
1.39 mW, and summed over the period it is the 1069.6 fJ that the script of
[A window, and a script](#a-window-and-a-script) computes. With the block's
check built, editing the columns runs no solver's action: only the tables are
written again.

- **The arithmetic is the formula language's**
  ([bench_format.md](bench_format.md#formulas)): `+`, `-`, `*`, `/`, `**`,
  `abs`, `exp`, `ln`, `log10`, `max`, `min`, `sqrt`, `to(...)` and the
  conversions of decibels, and its units. `<name>_check` types each column
  before anything simulates: `vod` in V, `power` in `V*A`, which
  `to(power, "mW")` states in mW, and `v(net("out")) + i(source("VDD"))`
  refused. A unit is what the operators give, as they write it:
  `v(net("out")) / v(net("inp"))` is in `V/V`, of no dimension as like units
  cancel, so one less it is `1 - t`, in `1`, or `q("1 V/V") - t`, in `V/V`.
- **Row *i* of a column reads row *i* of its operands and nothing else.** A
  crossing, a settling time, an integral, a derivative, a filter, a spectrum and
  an unwrapped phase read along the axis, so they are a script's
  ([Reading the tables](#reading-the-tables)) or a measurement type's. Nothing
  pairs two plots, as their solvers' rows differ.
- **A column reads the formulas and the columns before it.** A formula that
  reads a vector, `t = v(net("out")) / v(net("inp"))`, or another column's
  formula, as `scaled = 2 * t`, or that calls `phase`, `real` or `imag`, is a
  column's formula: a column reads it row by row, and no table exports it. Any
  other formula, as `period = r().clock_period`, and the words' fields, `r()`,
  `p()` and `condition()`, are one value that every row reads alike, at the
  condition that the call simulated at, `calls.arrow`'s `simulated_*`. A label
  that a formula names is refused, and so is a column that reads one after it.
- **One formula can be one value in a window and another in a column.** A window
  reads its formulas at the call's condition as its test writes it, and a column
  at the condition that it simulated at. They differ where an instance states
  `at = pvt(...)`: of a test at a supply of 0.9 whose measure is simulated at 1,
  `vdd = condition().vdd` is 0.9 of the nominal supply in a window and the
  nominal in a column.
- **A column reads an axis of the block's own that the test sweeps**, as
  `condition()["common_mode"]` of the StrongARM's `decisions`, whether or not
  the query's `where` names it, a query that simulates reads those that its
  `conditions` sweep, and an activity's query none. `<name>_check` refuses a
  call that a query exports whose condition has no value of one.
- **A label names no plot's axis**, `time`, `frequency` or `sweep`, which a
  plot's table holds beside its columns.
- **A look reads none of a spec's own words**, `process()`, `pdk()` or
  `layout()`, of the block that a check reads: `<name>_check` refuses them in a
  column, a formula and a window.
- **A computed column is labelled, and a bare term needn't be.** A computed
  column without a label is refused; `out := v(net("out"))` names a term's
  column `out`.
- **A row out of an operation's domain is what IEEE arithmetic gives it**, as
  numpy gives it: a quotient by 0 is infinite or NaN, a logarithm of 0 is −∞. A
  transient that starts from rest has `v(net("out")) / v(net("inp"))` NaN at its
  first row, and the column the rest.
- **A computed column's kind is `computed`** in its plot's table, where a bare
  term's is its vector's, `voltage` or `current`. A column of the bias point is
  of its one row ([The bias point](#the-bias-point)).

A column that reads one after it is refused so:

```text
later is a column after this one: a column reads the formulas and the columns before it
```

### Complex values

An AC analysis's vectors are complex. Of the OTA's loop gain
([ota.bench](../blocks/ota/ota.bench)), on gf180mcuD:

<!-- example: loop.look -->

```python
t = v(net("out")) / v(net("inp"))

look(
    queries = {
        "loop": query(
            test = "frequency_response",
            where = corners("tt") * temperatures(27),
            measure = "loop",
            columns = [
                loop_gain := t / (q("1 V/V") - t),
                gain_db := amplitude_db(abs(loop_gain)),
                angle := phase(loop_gain),
            ],
            doc = """
                The OTA's loop gain, T / (1 - T) of the follower's response T, as its type computes
                it, in dB and its phase.
            """,
        ),
    },
)
```

- **`+`, `-`, `*`, `/` and a whole power take complex values.** `loop_gain` is
  `T / (1 - T)` of the follower's response, as the `loop_gain` type computes it,
  and in `(V/V)/(V/V)`, which the operators give.
- **Four words take a complex value and give a real one**: `abs(x)`, its
  magnitude, as numpy's `abs` and the gain types compute it; `phase(x)`, its
  phase in degrees, within −180 and 180; `real(x)` and `imag(x)`, its parts. Of
  a real linear value, `phase` is 0 or 180, `real` the value and `imag` 0. A
  value in dB, a level or a temperature in °C has no parts, and is refused.
- **Every other function refuses a complex value**: `min`, `max`, `exp`, `ln`,
  `log10`, `sqrt`, the conversions of decibels, and `to(...)` but by a scale, as
  `mV` to `V`. Take `abs(x)` first.
- **In dB,** a ratio's magnitude is `amplitude_db(abs(x))`
  ([bench_format.md](bench_format.md#ratios-in-decibels)). `20 * log10(abs(x))`
  is the same figure as a number, in `1`, not a value in dB, which composes by
  ratio and is held to a limit in dB: `amplitude_db` is the word that gives dB.
  `to(abs(v(net("out"))), "dBV")` is a voltage's level against 1 V. A value in
  dB composes by ratio at each row, as a formula's does: `gain_db * q("6 dB")`
  is 6 dB more, and `gain_db ** 2` twice its dB.
- **A complex column is two fields**, `real(loop_gain)` and `imag(loop_gain)`. A
  real column of an AC plot is two too, its imaginary part 0, as the frequency's
  is ([The tables](#the-tables)).
- **Here they are the type's figures, where they correspond.** At 1 Hz,
  `abs(loop_gain)` is 404.9, the figure `dc_gain` to the bit. `gain_db` falls
  through 0 dB between 15.8 and 17.8 MHz, and where it crosses, interpolated
  against the frequency's logarithm, it is the type's `unity_gain_frequency`,
  16.0 MHz, and 180 degrees plus `angle` there its `phase_margin`, 82.2 degrees.
  The type unwraps the phase, which is the same while it hasn't passed −180
  degrees.

A query's columns are held to every kind of analysis that its calls run, of the
simulations that `named` keeps where it states one ([Names](#names)): a column
that refuses a complex value, to an AC analysis's plot. `<name>_check` refuses
it where it plans the first round, and the tables' build otherwise, by the
query's name. A call that the names keep no plot of is held to neither its
columns nor its window, whose values its condition may not give. A first column
`big := max(v(net("out")), v(net("inp")))` here is refused so:

```text
query loop: call frequency_response/1/loop/0 runs an AC analysis, whose vectors are complex, and
a column refuses a complex value: loop.look:13:24: max takes a real value, and V (at 13:28) is
complex, as an AC plot's vectors are: take it of abs(x), its magnitude, phase(x), real(x) or
imag(x); narrow the query to the measures of one kind of analysis, usually with measure
```

### Which plots

A query exports every plot that its calls' measurement types planned, or those
of the simulations that `named` keeps ([Names](#names)), each its own table: of
a transient, an AC analysis, a DC sweep and an operating point. `plots.arrow`
says of what, by its `role`: `tran`, `ac`, `dc` or `op`. A call is often several
plots: a search runs several stages, a stage several simulations, and a
simulation several analyses, and each plot has its row. A noise analysis's two
plots, its spectrum, `noise`, and its totals, `noise_totals`, are listed with no
file, as no term names a vector of them. Where a query's calls run more than one
kind of analysis, of the simulations that `named` keeps where it states one, its
columns and its window are held to every kind; narrow the query, usually with
`measure` or `named`, where they don't fit. A window is evaluated where a kept
plot is a transient's or an AC analysis's, whose axis it is of.

A query **without columns**, or with `columns = []`, gives its calls and their
figures, and each plot's row with its rows' count and no file. It is how a look
reads every condition's figures of a test, or the figures of one whose plots it
doesn't export, as a noise analysis's.

### The window

`window = (start, stop)` limits the exported rows to a range of the axis, in the
axis's unit: a transient's time, in s, or an AC analysis's frequency, in Hz,
which only rise. A plot of neither, a DC sweep's or an operating point's, is
exported whole.

- **The rows are the solver's own**, from the last at or before `start` to the
  first at or after `stop`, so that a script can interpolate at either end.
  Nothing is thinned or resampled.
- **Without a window, every stored row is exported.**
- **A window outside what a plot stored is refused** when the table is written,
  with the range that was stored, as is a window in seconds over an AC plot.
- **Of a plot that is cut short**, of an analysis that aborted or followed an
  abort, the window keeps the rows that were stored within it, and none where
  the abort came before its start; it isn't refused.
- **A window changes no simulation.** It is applied when the table is written;
  ngspice simulated from 0 whatever a look exports.

A formula at the top of the file can give a window's ends:
`period = r().clock_period`, then `window = (period, 2 * period)`.

### The bias point

Every simulation keeps an operating point after its analyses
([simulations.md](simulations.md#what-every-simulation-keeps-of-its-operating-point)).
`keep_bias_point = True` exports it in place of the analyses' plots: where the
circuit sits, with each device's quantities.

<!-- example: bias.look -->

```python
look(
    queries = {
        "bias": query(
            test = "decisions",
            where = corners("ss") * temperatures(125) * sweep("common_mode", q("0.8 1")),
            columns = [v(net("DUT/tail")), v(net("outp"))],
            keep_bias_point = True,
            doc = """
                Where the comparator sits at that condition, and each device's quantities there.
            """,
        ),
    },
)
```

- **It is a plot of one row with no axis for each simulation and seed**, of role
  `capture` and of no analysis in `plots.arrow`. A call of several simulations
  has several. Here the one call's capture has `v(DUT/tail)` at 1.99 V and
  `v(outp)` at 3.3 V.
- **It holds more nets than an analysis's plot**: the fixture's nets and
  sources, and every net inside the block that the deck could name, before
  layout each but those whose path is too long for ngspice, after layout the
  schematic's nets that the extraction kept a node of. So `v(net("DUT/tail"))`
  needs no probe here, where the decisions' plots refuse it. It names each net
  inside the block by its path in the schematic, after layout too,
  `v(net("DUT/X1/mid"))`. An extracted netlist's flat node,
  `v(extracted_net("DUT/XX1.mid"))`, is read only where a binding names it so,
  as a type's probe or a look's save of it. Otherwise it is refused when the
  tables are written. The refusal names the nested path to write, `DUT/X1/mid`,
  where that path is a net of the schematic, not a terminal or a port, that the
  capture binds. Where the capture's plot is stored, the plot must also hold
  that net's vector. Where none is, as where the operating point wasn't found,
  the binding alone is enough, and the nested path then reads the placeholder's
  NaN. A term of the schematic that the capture doesn't hold is refused when the
  tables are written, by its name; `<name>_check` can't prove it.
- **It holds no terminal's or port's voltage**, `v(term("DUT/M1.g"))`: its nets
  are each at its named node, and no unit's or port's, so `<name>_check` refuses
  one, saying to read the net that it is on by its name, or the query's
  analyses. An activity's capture reads it at its net
  ([A query of an activity](#a-query-of-an-activity)).
- **`devices.arrow`** has each quantity of each device that the capture lists
  ([The tables](#the-tables)): here 12 of each of the StrongARM's 15 MOSFETs,
  and each source's current. `DUT/M0`, the tail's, has a `vgs` of 0 V and a
  `vds` of 1.99 V: the clock is low at its DC value, so the comparator is
  precharged and its tail is off.
- **It is not time 0 of a transient.** It is solved at the sources' DC values,
  after the analyses, at the tolerance of the last of them.
- **Where its operating point wasn't found**, which fails no session, the
  capture's row of `plots.arrow` says so, `solved` 0, where a found one's is 1.
  Its plot's row is there with NaN in each column, a placeholder, as a plot's
  table holds no null, and `devices.arrow` has none of its devices. Read
  `solved` before a capture's values: a NaN there is no value of the solver's.
- **A computed column is of the capture's one row**, which holds no complex
  value ([Computed columns](#computed-columns)), and NaN where the operating
  point wasn't found.
- **Without columns**, a query of the bias point gives its calls, their figures
  and `devices.arrow`, and no plot's table. A window keeps a capture whole and
  isn't evaluated.
- **A query that simulates reads it too**, of its own pool's sessions
  ([A query of the look's own](#a-query-of-the-looks-own)):
  `simulate = [bench().decisions]` at a condition that no test runs, with
  `keep_bias_point = True` and `columns = [v(net("DUT/tail"))]`, gives where the
  comparator sits there. A net inside the block that the type doesn't probe,
  which the query's analyses' plots refuse, needs no save here.

## The target

```starlark
load("@ledare//ledare/spec/look:look.bzl", "ledare_look")

ledare_look(
    name = "slow",
    src = "slow.look",
    block = "//blocks/strongarm",
    pdk = "gf180mcuD",
    reads = ["spec"],
)
```

The file says what to read; the target says of what. Every target is `testonly`.

| Attribute | Says |
| -- | -- |
| `src` | The look's file. |
| `block` | A block, a variant or a sweep's variant. Of an unfinished one, its library, `:<name>_library`, which its own package can name ([BUILD](writing_a_block.md#build)): the look reads the pools declared under `<name>`. A block without a spec has no spec pool, and the look fails to build. |
| `pdk` | One of the block's PDKs. |
| `reads` | The block's pools that the queries read: `"spec"` for tests, `"electromigration"` for activities. A look whose queries all simulate reads none. |
| `plans` | `True` declares a pool of the look's own, of its queries that simulate, `<name>_simulations`, `manual`. |
| `simulation_stages` | The stages of the look's own pool: 1 unless a measure's type searches, then what its searches need. |
| `postlayout` | `True` reads the spec's pool after layout, of the extracted netlist, and gives a pool of the look's own the extracted netlist too, `<name>_postlayout_simulations`. A block without a layout has none, and the look fails to build, naming the target that isn't there. Of a block or a variant whose [`pex`](writing_a_block.md#how-much-of-the-wiring-a-simulation-has) reduces its wiring, both pools simulate the reduced netlist, which lacks many of the extraction's nets inside a wire: to read one, look at a target without `pex`. |

The target states its sources because Bazel must know a target's inputs before
an action reads the file. The check holds the file to them both ways: a query
whose source the target doesn't state is refused with what to add, and so is a
stated source that no query uses, which would build a pool for nothing. To set
the schematic's and the extracted netlist's tables side by side, declare two
targets of one file, one with `postlayout = True`. A look needs no visibility of
the block's pools, which stay private: a look in any package that can see the
block reads them.

| Target | Builds | Simulates | Tag |
| -- | -- | -- | -- |
| `<name>_check` | A test: the file's check, below. | No | none |
| `<name>_plan` | Each query's calls, with each one's id, its condition as written and as simulated, its seed, and its first stage's simulations, their names, analyses, probes and the look's saves, and of an activity's its stored entry; and of a pool of the look's own, each first-round session, by its digest, with whether it is in the block's check's first round. A search's later stages are listed as planned as it runs. | No. Of an activity's query of a block with a layout, it draws and extracts the layout, which the electromigration pool's first round reads. | `manual` |
| `<name>` | The tables, `bazel-bin/<package>/<name>/`. | The block's spec pool and electromigration pool, where they aren't built, and a pool of the look's own, of whose sessions a cache answers those that a build solved before. | `manual` |
| `<name>_python` | Runs a Python script on the tables, building them first ([Reading the tables](#reading-the-tables)). | As `<name>` | `manual` |

`<name>_plan` answers what you can't learn from the file before building, which
calls a query has and how many plots each starts with:

```text
query sample_17: test offset, the spec's pool of the schematic netlist, 1 call
  call offset/0/offsets/16
    as written: corner tt, passive corner tt, 27 degC, supply 1 of the nominal
    as simulated: corner tt, passive corner tt, 27 degC, supply 1 of the nominal, sample 17
    seed: 17
    stage 0: 1 simulation; a search's later stages are planned as it runs
      simulation 0: tran to 3e-07 s in steps of 1.25e-11 s; probes none
```

A simulation that its type named is listed with its name,
`simulation 0 named "coarse scan": ...`. What a search adds after its first
stage, as the StrongARM's `threshold` brackets its decision threshold in three
stages, is known only once it runs: the tables have each stage's plots.

### The check

`<name>_check` is the one target that isn't `manual`, and it solves and draws
nothing. It checks the file's structure and formulas; each name, of a test, an
activity, a measure, a seed and a simulation ([Names](#names)); each axis that
`where` names, and of a test's query that each of its conditions matches a call
that the pool runs; each term, a net or a source of the fixture, or a net, a
terminal or a port inside the block that its schematic has; and, against the
first planning round of the block's spec pool before layout, and of a query that
simulates against its own pool's on the schematic, that each call's simulations
save each term inside the block, by the type's probe or the look's save, and
that the window is of each transient's or AC analysis's axis; of a query of the
bias point, neither, as it reads the capture. Of a look that plans a pool, that
round runs the pool's planning, so that a measure that it can't plan, as a
search of too few stages, fails the check.

It plans neither round where the round would draw a layout: of a variant with
`pex_overrides`, whose block under test has the extracted netlist of a block
below it. Then it proves none of the round's rules: a measure that the look's
pool can't plan, as a search of too few stages, fails the build of the pool's
first round, which `<name>_plan` and `<name>` build, and a term inside the block
that a simulation doesn't save, and a window of another axis, fail the build of
the tables, `<name>`, each naming its query.

What it can't prove the tables' action holds when the look is built, each by the
query's name: an activity's `where`, a path that its pool doesn't save, and what
its columns and its window read at its calls' conditions, as it reads nothing of
the electromigration pool; a term that a capture doesn't hold, a window outside
what a plot stored, a term or a window of what a search plans after its first
stage, a name that no simulation of the first stage has of a query of a search
or of a query whose calls the first round doesn't all plan, the terms and the
window of a query after layout of a test that the round before layout doesn't
plan, as the StrongARM's `gradient`, and a path that only the extracted netlist
has, a piece of a wire, which `<name>_check` names as left there.

## The tables

`<name>` is a directory of Arrow IPC files, and of a look with a
`wiring_ablation(...)` its tables as text beside them. The schema's metadata of
each, `calls.arrow`, `figures.arrow`, `plots.arrow`, `devices.arrow` and each
`plots/<n>.arrow`, states the block, `ledare.look.block`, as
`//blocks/strongarm:strongarm`, and the PDK, `ledare.look.pdk`; and, where the
block's `pex` reduced the wiring of the extracted netlist, how far,
`ledare.look.wiring`, as `extracted wiring reduced, from 176 nodes to 35`, which
`<name>_plan` lists first. Of a variant that states `pex_overrides` it names the
extracted blocks. A plot's table of a plot that is cut short, of an analysis
that aborted or followed an abort, is marked too, `ledare.waveforms.failed`,
`aborted` or `failed after`, as the plot that the simulator stored is. A
quantity's column states its unit in its field's metadata,
`ledare.waveforms.unit`. Values are the solver's doubles; nothing is thinned.

| File | A row for each |
| -- | -- |
| `calls.arrow` | Call that a query exports. |
| `figures.arrow` | Field of each measured call's result. |
| `plots.arrow` | Plot of each exported call. |
| `plots/<n>.arrow` | Row of one stored plot, in one query's columns and window. |
| `devices.arrow` | Quantity of each device that a capture lists, of a query of the bias point. |
| `wiring_ablation/<query>/<measure>/<figure>.txt` | Case of a wiring ablation, sorted by what it changes ([Which wiring changes a figure](#which-wiring-changes-a-figure)). |

**`calls.arrow`.** Its key is the query and the call.

| Column | Holds |
| -- | -- |
| `query` | The query's name. |
| `call` | The call's id, `decisions/11/cycles/0`, of a query that simulates `warm/0/decisions/0`, or of an activity's `positive_at_0_8_of_supply/17`. |
| `pool` | `spec`, `look` of a query that simulates, or `electromigration` of an activity's. |
| `netlist` | `schematic` or `extracted`; an activity's is `extracted` of a block with a layout. |
| `test`, `measure` | The test, null of a query that simulates, and the measure's label; each null of an activity's. |
| `activity` | The activity, of an activity's query; else null. |
| `index`, `sample` | The condition's place in the test's full list, the query's conditions or the pool's of the activity, and the sample's in its whole population, each from 0; `sample` null of an activity's. |
| `corner`, `passive_corner`, `temperature`, `supply`, each axis of the block's own, `gradient` | The condition as the spec wrote it: the temperature in degC, the supply as a fraction of the nominal, an axis in the unit that its field states. `gradient` is a gradient's case, else null. |
| `simulated_corner`, `simulated_passive_corner`, `simulated_temperature`, `simulated_supply`, `simulated_<axis>`, `simulated_gradient` | The condition as it was simulated, which differs where an instance states `at = pvt(...)` (with any explicit supply above the PDK's voltage cap lowered to the cap), and of an activity's in the passive corner where one simulation stands for several conditions. |
| `seed` | The Monte Carlo sample's seed, or null. |
| `wiring_ablation` | Only in a look with a `wiring_ablation(...)`: the call's case, `all wiring`, `no wiring`, `C`, `R`, `C outn+outp\|vdd` or `R tail`; null of any other call. |
| `wiring_ablation_capacitance` | Beside it, the capacitance that the case takes out, in F; null of a case that takes out none, and of any other call. |
| `status` | `measured`; `refused` where the type's extraction refused the call; `aborted` where an analysis of one of the call's simulations aborted; or `failed after` where its analyses only followed an abort in the same reading of the circuit, which may be another call's. A call of several simulations is `aborted` where any of them is. An activity's, which no type extracts, is `measured` where its simulation completed. |
| `error` | The refusal's words, ngspice's of an abort, or null. |
| `log` | Of `aborted` and `failed after`, the tail of the simulator's log; else null. |
| `abort` | Of `failed after`, the plot of the analysis that aborted, `<session>/<file>`, its session's digest and its file there; else null. |

A call that failed has no figures: its type isn't asked to measure what a failed
simulation stored.

**`figures.arrow`.** A row for each field of each measured call's result, as its
measurement type extracted it, so that `decision_time` stands beside the
waveform that it was read of.

| Column | Holds |
| -- | -- |
| `query`, `call` | The call. |
| `field` | The field's path as a spec writes it: `cycles[1].decision_time`, `voltages["tail"]`. |
| `kind` | `quantity`, `number`, `boolean` or `string`. |
| `value` | A quantity's or a number's value, a boolean as 0 or 1; null where the type left the field unset. |
| `unit` | A quantity's unit. |
| `text` | A string's or an enum's text. |

**`plots.arrow`.** A row for each plot of each exported call.

| Column | Holds |
| -- | -- |
| `query`, `call` | The call. |
| `stage` | The stage of the call's search, from 0. |
| `simulation` | The simulation's place among the call's simulations of that stage. |
| `name` | The name that the simulation's type gave it, `"fine scan"`, or null where it gave none ([Names](#names)). |
| `analysis` | The analysis's place among the simulation's, or null of a capture. |
| `role` | `tran`, `ac`, `dc`, `op`, `noise` or `noise_totals`; `shunt`, the second run of the AC analysis of a type that breaks a loop, beside its first run's `ac`, both of one analysis; or `capture`, the operating point that a simulation kept, of a query of the bias point. |
| `seed` | The plot's Monte Carlo seed, or null. |
| `session` | Its solver session's digest. |
| `rows` | Its rows, within the query's window. |
| `outcome` | What became of its analysis: `completed`, `aborted`, or `failed after`, as of a call's status. Of a capture, of the reading of the circuit that kept it. |
| `file` | Its table, `plots/<n>.arrow`, or null of a noise analysis's plots, of a query without columns and of a plot of no rows. |
| `solved` | Of a capture, 1 where its operating point was found and 0 where it wasn't, its table's values then NaN; null of an analysis's plot. |

**`plots/<n>.arrow`.** One query's columns and window of one stored plot, in the
format of a simulated plot
([simulations.md](simulations.md#what-every-simulation-keeps-of-its-operating-point)):
its axis first, where it has one, then each column, each float64 in its unit.
Its Arrow fields are named so:

| Plot | Axis | A column `v(out)` |
| -- | -- | -- |
| A transient's | `time` | `v(out)` |
| An AC analysis's, complex | `real(frequency)`, `imag(frequency)` | `real(v(out))`, `imag(v(out))` |
| A DC sweep's | `sweep` | `v(out)` |
| An operating point's, or a capture's | none | `v(out)` |

Every vector of a complex plot is two fields, its real and its imaginary parts,
its axis too, whose imaginary part is 0: read an AC plot's frequency as
`plot["real(frequency)"]`. Within a query, calls that read one stored plot in
one range of rows name one file. Two queries never share one.

**`devices.arrow`.** A row for each quantity of each device that each capture of
a query of the bias point lists, none of a look without one.

| Column | Holds |
| -- | -- |
| `query`, `call` | The call. |
| `stage`, `simulation`, `seed` | The capture's simulation, as `plots.arrow` gives it. |
| `device` | The schematic's path inside the block under test, `DUT/M1` or `DUT/X1/MN`, where the device is the block's, after layout as the layout places it; else its card, `VDD`, and of an activity's metered testbench, which places the block's devices flat, `METERED0`. |
| `card`, `piece` | The card that ngspice built it of, `DUT.M1`, and the piece of the card that a PDK's cell builds, or null. After layout one schematic device may be several cards, its fingers. |
| `class` | `mosfet`, `resistor`, `capacitor`, `diode`, `source` or `other`. |
| `quantity` | ngspice's word: of a MOSFET `id`, `vgs`, `vds`, `vbs`, `vth`, `vdsat`, `gm`, `gds`, `gmbs`, `cgg`, `cgs` and `cgd`; of a diode `id`, `vd`, `gd` and `cd`; of a source `i` or `v`. |
| `value` | Its value, or null where the device has none. |
| `unit` | Its unit: `A`, `V`, `S` or `F`. |

## Reading the tables

Ledare pins PyArrow, so a look's tables need nothing installed. Choosing and
grouping calls is PyArrow's, and what a calculator does with a waveform is
numpy's.

### `<name>_python`

`<name>_python` runs a Python script, or a line given with `-c`, with PyArrow
and numpy, and the tables' directory, absolute, as `sys.argv[1]`; the arguments
after the script follow it. It depends on the tables, so one command builds and
reads them:

```sh
bazel run //scratch/looks/strongarm:second_period_python -- read.py
bazel run //scratch/looks/strongarm:slow_python -- -c 'import sys; print(sys.argv[1])'
```

- **A script's relative path is the directory's that `bazel run` was started
  in**, not the runfiles', where `bazel run` runs the program: `read.py` above
  is the file beside you, as `python read.py` would find it. An absolute path
  works too.
- **The script runs in that directory**, so a file that it writes, a CSV or a
  figure, lands there, and it can import a module beside it.
- **`ledare.spec.look.tables`** is importable, as are `pyarrow` and `numpy`.

### The library

`@ledare//ledare/spec/look:tables` opens a look's tables as PyArrow tables, for
a project's own Python targets:

```python
from ledare.spec.look.tables import open_tables, solved, unit

tables = open_tables(directory)
tables.calls, tables.figures, tables.plots, tables.devices  # pyarrow.Table, each mapped
tables.block, tables.pdk  # what the metadata states
plot = tables.plot("plots/0.arrow")  # a plot's table, by plots.arrow's file
unit(plot, "v(outp)")  # "V"
for row, table in tables.plots_of("slow", "decisions/11/cycles/0"):
    ...  # each plot of a call: its row of plots.arrow, and its table or None
solved(row)  # of a capture, whether its operating point was found; else None
```

A test or a binary of your own takes the tables as data and finds them by their
runfiles path, with `open_runfile`:

```starlark
load("@rules_python//python:py_test.bzl", "py_test")

py_test(
    name = "slow_test",
    srcs = ["slow_test.py"],
    args = ["$(rlocationpath :slow)"],
    data = [":slow"],
    deps = ["@ledare//ledare/spec/look:tables"],
)
```

```python
import sys

from ledare.spec.look.tables import open_runfile

tables = open_runfile(sys.argv[1])
```

This look reads the pool of a block's own spec check, which `bazel test //...`
runs too, so the test adds no simulation. Tag a test `manual` where its look
simulates, with `plans = True`, or reads a target whose checks are `manual`, as
a sweep's variant's are.

Each file is an Arrow IPC file, so `pyarrow.ipc.open_file(path).read_all()`
reads it too, and any tool that reads Arrow opens it.

## A mismatch budget

A check says how far a Monte Carlo figure spreads. A **budget** says which
devices make that spread: it simulates the check's samples again with mismatch
dealt only to chosen groups of devices, and a script sets each group's spread
beside the whole. It answers where to spend area, or which child of a parent
owns its offset. It is a look of a query for each group, each a population that
says which devices vary, with `only` or `without`
([A query of the look's own](#a-query-of-the-looks-own)). A budget of the
StrongARM's offset, whose `offset` test checks `3 * sigma(offsets.offset)` of 30
samples:

<!-- example: budget.look -->

```python
look(
    queries = {
        "full": query(
            simulate = [offsets := monte_carlo(bench().offset, samples = 30)],
            doc = """
                The offset at the check's 30 samples, every device varying: the check's sessions.
            """,
        ),
        "matched": query(
            simulate = [offsets := monte_carlo(bench().offset, samples = 30, only = [])],
            seeds = [1],
            doc = """
                The matched baseline: no device varies, so one sample stands for every seed, as the
                bench reads nothing of the sample's number.
            """,
        ),
        "input_pair": query(
            simulate = [
                offsets := monte_carlo(
                    bench().offset,
                    samples = 30,
                    only = [part("DUT/M1"), part("DUT/M2")],
                ),
            ],
            doc = "The input pair alone varying.",
        ),
        "latch": query(
            simulate = [
                offsets := monte_carlo(
                    bench().offset,
                    samples = 30,
                    only = [part("DUT/M3"), part("DUT/M4"), part("DUT/M5"), part("DUT/M6")],
                ),
            ],
            doc = "The latch alone varying, its NMOS M3 and M4 and its PMOS M5 and M6.",
        ),
        "rest": query(
            simulate = [
                offsets := monte_carlo(
                    bench().offset,
                    samples = 30,
                    without = [
                        part("DUT/M1"),
                        part("DUT/M2"),
                        part("DUT/M3"),
                        part("DUT/M4"),
                        part("DUT/M5"),
                        part("DUT/M6"),
                    ],
                ),
            ],
            doc = """
                Every device but the input pair and the latch varying: the tail and the reset and
                dummy switches. With the two groups above, it takes each device once.
            """,
        ),
    },
)
```

```starlark
ledare_look(
    name = "budget",
    src = "budget.look",
    block = "//blocks/strongarm",
    pdk = "gf180mcuD",
    plans = True,
)
```

- **Every query simulates the check's measure at the check's samples and
  conditions**: the test's population, `samples = 30`, and its conditions, here
  none, so the nominal one. So `full` plans the check's simulations, whose
  transients merge into no other session, and its requests are the check's: a
  cache that holds the check's sessions answers them
  ([What a look builds](#what-a-look-builds)). `<name>_plan` says so of each.
  The offset's type, `comparator_offset`, scans in one transient and doesn't
  search, so the target needs no `simulation_stages`.

- **The queries pair seed for seed.** A device's draw at a seed is a hash of the
  seed and the device, and a mask decides only which devices draw, so each
  device that varies in a query draws at seed *k* what the check's seed *k*
  deals it. A script pairs the calls of the queries by their condition's index
  and their seed, both columns of `calls.arrow`.

- **The baseline, `only = []`**, deals no device on the mismatch models, so a
  group's effect at seed *k* is `dy_g(k) = y_g(k) − y_0(k)`, of the same models
  either side. `seeds = [1]` keeps one call at each condition, which the script
  reads at every seed, where that one baseline serves every seed
  ([Seeds](#seeds)), as `offset`'s parameters read nothing of the sample's
  number. Where it doesn't, leave `seeds` out, and the script subtracts each
  seed's baseline.

- **An isolated group, `only = [...]`, says what a group makes alone.** Groups
  that share no device, with `without` of their union, the rest, take each
  device that varies once: a **cover**. Over a cover, the residual
  `r(k) = dy_full(k) − Σ_g dy_g(k)` is what superposition misses at seed *k*.

- **A leave-one-out group, `without = [...]`, says what a group adds where every
  other device varies.** A closed-loop or a nonlinear block wants it: where one
  group's offset moves the operating point that another works at, `only` of the
  second measures it at an operating point that the real part never sees.
  `without = [part("DUT/XC")]` of a comparator whose first stage `XA` drives a
  cancelling charge pump `XC` keeps `XA`'s whole offset driving it. Its figures
  are the spread without g, `sigma(y_without_g)`, and the marginal effect,
  `d_g(k) = y_full(k) − y_without_g(k)`. A group's isolated spread and its
  marginal one can differ where the groups couple, but also where the measure
  resolves its figure coarsely: an effect smaller than a step can move one
  query's figure across a step's boundary and not another's. Before reading a
  difference as the circuit's, check what the measure resolves. A look may hold
  both kinds of query.

The tables hold every figure of every call. A script reads the measure's field
from them, pairs the calls and computes the budget:

<!-- example: budget.py -->

```python
"""Reads the look `budget`'s tables: how much of the StrongARM's offset
spread each group of devices makes, by isolated groups that cover every
device once, against the matched baseline, paired seed by seed."""

import sys

import numpy as np
import pyarrow.compute as pc

from ledare.spec.look.tables import open_tables

MEASURE, FIELD, FACTOR = "offsets", "offset", 3  # 3 * sigma(offsets.offset)
FULL, BASELINE, GROUPS = "full", "matched", ["input_pair", "latch", "rest"]

tables = open_tables(sys.argv[1])
calls = tables.calls.filter(pc.equal(tables.calls["measure"], MEASURE))
figures = tables.figures.filter(pc.equal(tables.figures["field"], FIELD))
# A failed call has no figures: the left join keeps its row, its value null.
rows = calls.join(figures, keys=["query", "call"], join_type="left outer")

# Each sample's figure by query, then condition index and seed; None where
# the call isn't measured or its field is absent or null.
y: dict[str, dict[tuple[int, int], float | None]] = {}
for row in rows.to_pylist():
    measured = row["status"] == "measured" and row["value"] is not None
    y.setdefault(row["query"], {})[row["index"], row["seed"]] = (
        row["value"] if measured else None
    )


def baseline(index: int, seed: int) -> float | None:
    """The matched figure at a seed, or the one sample that `seeds = [1]` kept."""
    return y[BASELINE].get((index, seed), y[BASELINE].get((index, 1)))


def share(numerator: float, denominator: float) -> str:
    return f"{numerator / denominator:7.1%}" if denominator > 0 else "undefined"


for index in sorted({index for index, _ in y[FULL]}):
    seeds = sorted(seed for i, seed in y[FULL] if i == index)
    missing = {
        query: [s for s in seeds if y[query].get((index, s)) is None]
        for query in [FULL, *GROUPS]
    }
    missing[BASELINE] = [s for s in seeds if baseline(index, s) is None]
    for query, lost in missing.items():
        if lost:
            print(f"{query}: no figure at seeds {lost}")
    # The seeds at which every query has a figure, so that every figure
    # below pairs the same samples.
    kept = [s for s in seeds if not any(s in lost for lost in missing.values())]
    print(f"condition {index}: {len(kept)} paired samples of {len(seeds)}")
    if len(kept) < 2:
        print("  too few for a spread: the budget is undefined")
        continue
    y0 = np.array([baseline(index, s) for s in kept])
    full = np.array([y[FULL][index, s] for s in kept])
    dy = {g: np.array([y[g][index, s] for s in kept]) - y0 for g in GROUPS}
    dy_full = full - y0
    residual = dy_full - sum(dy.values())

    variance = {g: np.var(dy[g], ddof=1) for g in GROUPS}
    cover = sum(variance.values())
    var_full = np.var(dy_full, ddof=1)
    print(f"  full spread {FACTOR} sigma {FACTOR * np.std(full, ddof=1) * 1e3:.2f} mV")
    print("  group        sigma    mean shift  isolated share  projection share")
    for g in GROUPS:
        projection = np.cov(dy[g], dy_full, ddof=1)[0, 1]
        print(
            f"  {g:<10} {np.sqrt(variance[g]) * 1e3:6.2f} mV {dy[g].mean() * 1e3:7.2f} mV"
            f"      {share(variance[g], cover):>9}         {share(projection, var_full):>9}"
        )
    print(
        f"  residual max {np.abs(residual).max() * 1e3:.2f} mV,"
        f" rms {np.sqrt(np.mean(residual**2)) * 1e3:.2f} mV;"
        f" sqrt of the groups' summed variances {np.sqrt(cover) * 1e3:.2f} mV"
        f" against sigma(dy_full) {np.sqrt(var_full) * 1e3:.2f} mV"
    )
```

```sh
bazel run //scratch/looks/strongarm:budget_python -- budget.py
```

```text
condition 0: 30 paired samples of 30
  full spread 3 sigma 13.98 mV
  group        sigma    mean shift  isolated share  projection share
  input_pair   3.48 mV    0.07 mV          66.6%             62.5%
  latch        2.47 mV   -0.68 mV          33.4%             32.4%
  rest         0.00 mV    0.00 mV           0.0%              0.0%
  residual max 2.03 mV, rms 1.05 mV; sqrt of the groups' summed variances 4.27 mV against sigma(dy_full) 4.66 mV
```

- **It starts from the calls, not the figures.** It takes the rows of
  `calls.arrow` of the measure and joins the field's rows of `figures.arrow` to
  them, left, by query and call, so that a failed call, which has no figures,
  keeps its row. A sample has no figure where its call's `status` isn't
  `measured` or its field is absent or null. The script names each query's seeds
  without one and computes the budget over the seeds where every query has one,
  never dropping a seed from one group alone, which would break the pairing.

- **Every standard deviation, variance and covariance is of at least two paired
  values and divides by N − 1.** A share whose denominator is 0 is undefined,
  and the script prints it so; the spreads and the residual stay defined.

- **The full spread**, `3 * sigma(y_full)`, is the check's estimate at the
  check's samples and conditions, 13.98 mV here. The check judges not the
  estimate but its one-sided bound at 95 %
  ([simulations.md](simulations.md#populations)), 17.89 mV here against the 30
  mV limit. A budget splits the estimate; it doesn't qualify the block.

- **Each group's isolated spread**, `sigma(dy_g)`, is its spread alone, and its
  **mean shift**, `mean(dy_g)`, what it moves the mean by. Over tens of samples
  the shift differs from 0 even in a linear circuit, as the draws' own mean
  does, so read it against its standard error, `sigma(dy_g) / sqrt(N)`: a shift
  of many standard errors can show a rectifying, second-order effect. The
  latch's −0.68 mV here is 1.5 of its 0.45 mV, which shows none.

- **The isolated share**, `sigma(dy_g)² / Σ_j sigma(dy_j)²`, is of the sum of
  the cover's variances, never of `var(dy_full)`: on tens of samples the groups'
  draws correlate by chance, so the full variance holds cross terms that differ
  from 0 even in a linear circuit, and shares of it wouldn't sum to 1.

- **The projection share**, `cov(dy_g, dy_full) / var(dy_full)`, is how much of
  the full spread, sample by sample, moves with the group. It can be negative or
  above 100 %, and the cover's shares sum to
  `1 − cov(r, dy_full) / var(dy_full)`: read them beside the residual.

- **The residual**, `max |r(k)|`, `rms(r)`, and `sqrt(Σ_g sigma(dy_g)²)` against
  `sigma(dy_full)`, separates the samples' cross terms, where the two spreads
  differ and `r` is small, from nonlinearity, where `r` is large.

Here the input pair makes two thirds of the groups' summed isolated variances,
and the latch a third. That sum is 84 % of the full variance, 4.27 mV against
4.66 mV, and the projection shares, 62.5 % and 32.4 %, tell the same. The rest,
the tail and the switches, reads 0 at every seed, which is a result, not a
failure: a look judges nothing, so a group that adds no spread is an answer,
where a spec's qualification would refuse its samples. The `comparator_offset`
type reads the offset to within its scan's step, 120 mV over 59 steps, 2.03 mV,
so a group whose effect stays within a step can read the baseline's figure. The
residual is one step at 8 seeds of the 30 and 0 at the others. That is what the
scan's resolution gives where a sample's figure lands in another step in one
query than in another, but it doesn't rule out the circuit's coupling, which an
effect smaller than a step can show too. A finer scan would tell the two apart.

Built after the block's check, the first build of this look solved 13 sessions,
four of each group's and the baseline's one, and read `full`'s four from the
cache.

## Which wiring changes a figure

A figure that is worse after layout raises one question first: which of the
wiring does it. `wiring_ablation(...)` answers it. It simulates an instance of
the bench on the extracted netlist once for each part of the wiring, with that
part taken out, and writes what each one does to every figure. The answer says
what to redraw. The StrongARM's second decision at ss, 125 °C and a common mode
of 0.8 of the supply takes 643.8 ps as a schematic and 927.3 ps after layout.

Ask at the condition where the figure is worst. To find it, and to set the
figures before and after layout side by side, read the check's own: a query of
the test without columns ([Figures without plots](#figures-without-plots)), in
two targets of one file, one with `postlayout = True`. Then:

<!-- example: wiring.look -->

```python
look(
    queries = {
        "slow": query(
            simulate = [cycles := wiring_ablation(bench().decisions)],
            conditions = corners("ss") * temperatures(125) * sweep("common_mode", q("0.8 1")),
            doc = """
                The slowest decisions, with each part of the extracted wiring taken out in turn.
            """,
        ),
    },
)
```

```starlark
ledare_look(
    name = "wiring",
    src = "wiring.look",
    block = "//blocks/strongarm",
    pdk = "gf180mcuD",
    plans = True,
    postlayout = True,
)
```

```sh
# Prints the parts, with their capacitance, before anything simulates.
bazel run //scratch/looks/strongarm:wiring_plan

# The tables, one small text file for each figure.
timeout -k 60 -s INT 3600 bazel build //scratch/looks/strongarm:wiring
ls bazel-bin/scratch/looks/strongarm/wiring/wiring_ablation/slow/cycles/
```

`cycles.1.decision_time.txt` there is the figure `cycles[1].decision_time`, here
without the rows of the least effect:

```text
cycles[1].decision_time
extracted wiring aggressively reduced, from 112 nodes to 61

corner ss, passive corner tt, 125 degC, supply 1 of the nominal, common_mode 0.8 1
  case                      takes out     figure   change
  no wiring                   41.6 fF   626.3 ps   -301.0
  all wiring                            927.3 ps
taken out of all wiring:
  C                           41.6 fF   628.8 ps   -298.5
  C outn+outp|outn+outp       2.51 fF   791.6 ps   -135.6
  C outn+outp|vdd             3.73 fF   884.5 ps    -42.7
  C outn+outp|vss             2.13 fF   895.0 ps    -32.3
  C M1.d+M10.d|outn+outp      1.71 fF   899.1 ps    -28.2
  ...
  C vdd|vss                   6.59 fF   927.3 ps      0.0
  ...
  R                                     923.3 ps     -4.0
  R M1.d+M10.d                          925.4 ps     -1.8
  ...
the classes add up to: C -295.3 of -298.5, R -4.3 of -4.0
```

Without the 2.51 fF between the two outputs, 6 % of the capacitance, the
decision is 135.6 ps faster, of the 301.0 ps that all of the wiring adds. So a
redraw should try to move the outputs apart first. The largest part, 6.59 fF
between the supplies, does nothing.

### The cases

| Case | What the simulation goes without |
| -- | -- |
| `all wiring` | Nothing: the netlist that the check after layout simulates. |
| `no wiring` | All capacitance and resistance between the devices, which stay as they are drawn. |
| `C`, `R` | All of the capacitance, or all of the resistance. |
| `C a\|b` | The capacitance between net `a` and net `b`. Each capacitor is in one such case. |
| `R a` | The resistance of net `a`, which becomes one node. |

A net and its mirror image are one, `outn+outp`, by the schematic's `symmetric`
and `mirrored` pairs, inside placed blocks too, and what a case takes out is
counted of both. Taking the wiring off one side alone would measure the
imbalance that this makes, and not the wiring. A net without a `+` has no image
that the schematics give, and is taken alone, unless you
[name it with others](#nets-that-belong-together). A net inside a placed block
is named by its path, `XC/tail`.

### Reading it

- **First set `no wiring` beside the figure before layout.** Here 626.3 ps
  against 643.8 ps: the devices as drawn, whose shape sets their stress and
  junctions, are a little faster, and the wiring makes all of the slowdown. The
  devices can also be the most of it: on gf180mcuD the mirror bank's ratio moves
  by 1767 ppm after layout, 1849 by its devices and 82 the other way by its
  wires. No redraw of the wires would undo that.
- **A change says what the figure would be without that part.** It is no share
  of the whole. The last line shows whether the parts act on each other. Far
  from the whole, they do, and one part's change then depends on the others; or
  the changes are within what the measure resolves, as an offset that a scan or
  a search reads moves in its steps. Know that step before you read small
  changes. Near the whole, the line doesn't prove that the parts don't act on
  each other.
- **An infinite figure is often the finding.** A comparator that never decides
  after layout has a decision time of `inf`, and the table puts first the parts
  without which it decides.
- **Then redraw, and simulate again.** The table finds a cause and is no
  evidence for a spec. The check after layout has the last word.
- **It doesn't say which device a net's resistance matters to.** Wires share
  their way to a port, so a net's resistance has no parts that belong to one
  device. To try one, edit a session's deck by hand
  ([simulations.md](simulations.md#running-a-sessions-deck-by-hand)), and move
  matched devices together: one alone shows the imbalance, which can be several
  times the whole.

### Nets that belong together

Some wiring matters only together, as that of many alike slices, whose pairs of
nets are each too small to notice. `together` names nets that count as one, here
the two supplies:

<!-- example: supplies.look -->

```python
look(
    queries = {
        "slow": query(
            simulate = [
                cycles := wiring_ablation(
                    bench().decisions,
                    together = {"supplies": [port("DUT.vdd"), port("DUT.vss")]},
                ),
            ],
            conditions = corners("ss") * temperatures(125) * sweep("common_mode", q("0.8 1")),
            doc = "The slowest decisions, the two supplies' wiring taken as one net's.",
        ),
    },
)
```

```text
  C outn+outp|outn+outp       2.51 fF   791.6 ps   -135.6
  C outn+outp|supplies        5.86 fF   852.4 ps    -74.9
  C M1.d+M10.d|outn+outp      1.71 fF   899.1 ps    -28.2
```

- **`net("DUT/mid0")` is a net inside the block, `port("DUT.outp")` the net on
  one of its ports, and `part("DUT/XC")` every net inside a placed block** that
  none of its ports carries out.
- **List both nets of a mirrored pair.** A group with one of them is refused,
  with the net to add, as it would take the wiring off one side.
- **Name a group where the tables show nets apart that belong together.** A
  parent's nets on the two inputs of an amplifier have no `+` between them where
  the amplifier's own pair is only `mirrored`: the schematics don't say that the
  parent's nets are images.
- **For all that one net makes, group the others.** With every other net in a
  group `others`, `C others|outn+outp` and `C outn+outp|outn+outp` are all of
  the outputs' capacitance, where the table otherwise has a row for each pair.
- **Don't put a net that a loop break cuts into a large group.** The whole group
  keeps its resistance with it.
- `<name>_check` holds the groups to the schematic, before anything is drawn.

### What it takes and what it leaves

- **Any instance that a query simulates**, `bench().decisions`, `altered(...)`
  or one written whole, at any conditions, each with its own table. No
  `monte_carlo(...)`, and no `seeds` beside it.

- **The wiring that the target's simulations have**, by its `pex`
  ([writing_a_block.md](writing_a_block.md#how-much-of-the-wiring-a-simulation-has)).
  `"reduced"` and `"aggressively_reduced"` give the same parts of capacitance
  and nearly the same changes. **At `"capacitance_only"` the table has no `R`,
  which doesn't mean that the resistance does nothing.** To see all of it, look
  at a variant with the full extraction. The StrongARM's has an `R vss` that its
  own target's reduction leaves out:

  ```starlark
  ledare_variant(
      name = "strongarm_full",
      block = "//blocks/strongarm",
      pex = "full",
      processes = ["gf180mcuD"],
      simulation_stages = 4,  # as the block has, where it states them
  )
  ```

- **A simulation for each case and condition.** These 41 are 41 transients, of
  which the check had one. So ask at the one condition where the figure is
  worst.

- **At most 200 cases** of a measure at one condition. Name
  [groups](#nets-that-belong-together), or say how many parts you want:
  `wiring_ablation(bench().decisions, largest = 40)` keeps the 40 parts of most
  capacitance, and takes the others out together, as `C rest`. Size says little
  about effect. If `C rest` changes much, a group is missing or the number is
  too small.

- **A net that a loop break cuts keeps its resistance** in every case, and its
  image with it, as the break finds its cut there. The table says so.

- **No column may read a node of the wiring**, `extracted_net(...)`, and no
  column or probe a net that no device is on, as some cases don't have it.

- **A case that can't be measured is a row that says why.** The exception is a
  type that searches, as `decision_threshold` does: a case in which the search
  gives up and can't plan its next stage fails the look's build, as it would a
  check's, and the message names the case.

- **A list of more than 100 elements**, a waveform's samples, has no tables. Its
  file says how many there are, and `figures.arrow` has them.

For a script, `calls.arrow` has each call's case and the capacitance that it
takes out ([The tables](#the-tables)). Pair the cases by that name, as a figure
made of two measures does, and not by a call's id, whose last part a redraw
moves.

## What a look builds

A query that simulates solves in a pool of the look's own. Each of its sessions
is keyed by its request where the build maps paths, as the project template's
`.bazelrc` sets ([simulations.md](simulations.md#bazel-ownership-and-caching)):
a session of a request that a build solved before, the block's check's, as
`sample_17`'s above, or an earlier look's, is a disk or remote cache's hit while
the cache holds it, and only the others solve. A session is the check's only
where its whole request is: a stage's operating points and AC analyses whose
decks differ only in their sources' DC values merge into one session
([simulations.md](simulations.md#bazel-ownership-and-caching)), so a look that
plans fewer of them than the check, as one supply of the three that a check's
test sweeps, gets another request and solves, though each of its simulations is
one that the check simulated. `<name>_plan` says which of its first round's
sessions the check's first round plans too, by digest and set of models, and
nothing of a search's later stages. Without path mapping, each of its sessions
solves again. A session that saves a vector inside the block that the type
doesn't is in no check, as the saved vector is in the deck: it solves once
([A net that the type doesn't probe](#a-net-that-the-type-doesnt-probe)).
Changing a query's `window`, or its `columns` while the nets that it saves stay
the same, solves nothing.

An activity's query reads the block's electromigration pool, which the block's
sign-off builds: with it built, building the look runs no simulation, and
changing `columns`, `window` or `where` solves nothing.

A test's query reads the block's spec pool, which the block's spec check builds:

- **With the check built, building the look runs no simulation**, with path
  mapping or without: its sessions are the check's own.
- **Changing `columns`, `window`, `where`, `measure` or `seeds` solves
  nothing.** Only the action that writes the tables runs again.
- **The tables are the target's declared outputs**, so a build that names the
  look downloads them from a remote cache or executor: with
  `--remote_download_outputs=toplevel`, Bazel's default, the tables arrive, and
  no plot and no session's result of the pool does, where the action that writes
  the tables is a hit of the remote cache or runs remotely. Where it runs
  locally, as the first build of a new or edited look against a cache alone
  does, it reads the pool's plots and sessions' results, and they arrive. So
  does whatever another local action reads: the removal of a pool's stale
  results runs locally, before anything reads the pool, and reads its requests,
  about 1.5 MB of files for the StrongARM's spec pool.
- **An analysis that ngspice aborts is recorded in its session**, and the pool's
  build goes on
  ([simulations.md](simulations.md#when-an-analysis-doesnt-complete)): the call
  is `aborted` or `failed after` in `calls.arrow`, with ngspice's words and the
  log's tail, and its plots hold what ngspice stored
  ([The tables](#the-tables)). Its check's report fails at the call's condition.
  Any other failure of a simulation, as a deadline, still fails the pool's
  build, and so the look's. To run the aborted analysis again, or from time 0,
  run its session's deck by hand
  ([simulations.md](simulations.md#running-a-sessions-deck-by-hand)).

## Keeping a look

Most looks are a debugging session's and go stale as the block changes: keep
those in a scratch package, as this repository's git-ignored `scratch/`. A look
that a block's README or a decision cites is worth keeping beside the block, in
its package or one beside it, so that the figure quoted names the target that
reproduces it. Three rules make a kept look safe:

1. **Nothing that `bazel build //...` reaches simulates or draws.** A look's
   `<name>`, `<name>_plan` and `<name>_python` are `manual`; build them by their
   names.
2. **One check isn't `manual`.** `<name>_check` solves nothing, so
   `bazel test //...` keeps the look's names, conditions and columns true to the
   block's bench and spec as they change.
3. **It says what question it answers**, in each query's `doc`. Its results stay
   build outputs: check in the look, never its tables.

A sweep is kept the same way ([sweeps.md](sweeps.md#keeping-a-sweep)).

## Examples

The StrongARM's ([strongarm.bench](../blocks/strongarm/strongarm.bench),
[strongarm.spec](../blocks/strongarm/strongarm.spec)) on gf180mcuD, each a file
of `scratch/looks/strongarm/` with a target as the quick start's. Its
`decisions` test runs at every corner, at −40 and 125 °C, and at a common mode
of 0.5 and 0.8 of the supply, 20 calls; its measure, `cycles`, is a
`comparator_cycles` of one 20 ns transient, four cycles of a 5 ns clock, which
probes no net inside the block.

### A window, and a script

<!-- example: second_period.look -->

```python
period = r().clock_period

look(
    queries = {
        "second_period": query(
            test = "decisions",
            where = corners("ss") * temperatures(125) * sweep("common_mode", q("0.8 1")),
            columns = [
                v(net("clk")),
                v(net("outp")),
                v(net("outn")),
                v(net("vdd")),
                i(source("VDD")),
            ],
            window = (period, 2 * period),
            doc = """
                The second clock period of those decisions, with the supply's voltage and current,
                for a script to compute the outputs' difference and the energy drawn.
            """,
        ),
    },
)
```

Editing the quick start's file into this runs no simulation: only the tables are
written again. The plot's table has 419 rows, from 5 ns to 10 ns. A script,
`read.py` beside you, reads along its time axis, which no column can, and sets
the type's figure of the same cycle beside it:

<!-- example: second_period.py -->

```python
"""Reads the look `second_period`'s tables: for each call, when the outputs
part by half the supply after the clock rises, and the energy drawn from the
supply over the period, beside the type's figures of the same cycle. Both
read along the time axis, which a column can't: a script's to do."""

import sys

import numpy as np
import pyarrow.compute as pc

from ledare.spec.look.tables import open_tables

tables = open_tables(sys.argv[1])
figures = tables.figures
for call in tables.calls.to_pylist():
    for row, plot in tables.plots_of(call["query"], call["call"]):
        if plot is None:
            continue
        time = plot["time"].to_numpy()
        vod = plot["v(outp)"].to_numpy() - plot["v(outn)"].to_numpy()
        vdd = plot["v(vdd)"].to_numpy()
        clk = plot["v(clk)"].to_numpy()
        # The supply's current is into its positive terminal: negative while
        # it sources.
        power = -vdd * plot["i(VDD)"].to_numpy()
        energy = np.trapz(power, time)
        # The clock's rising edge within the period: it is still high at
        # the period's start, as the last period's evaluation ends there.
        rising = np.flatnonzero((clk[:-1] <= vdd[:-1] / 2) & (clk[1:] > vdd[1:] / 2))
        rose = time[rising[0] + 1]
        parted = time[np.argmax((time > rose) & (np.abs(vod) > vdd / 2))]
        # The type's figures of the period's cycle, the second, cycles[1].
        own = figures.filter(pc.equal(figures["call"], call["call"]))
        decision_time = own.filter(pc.equal(own["field"], "cycles[1].decision_time"))
        print(
            call["call"],
            f"parted {(parted - rose) * 1e12:.1f} ps after the clock rose;",
            f"the type's decision time {decision_time['value'][0].as_py() * 1e12:.1f} ps;",
            f"{energy * 1e15:.1f} fJ drawn over {row['rows']} rows",
        )
```

```sh
bazel run //scratch/looks/strongarm:second_period_python -- read.py
```

```text
decisions/11/cycles/0 parted 650.0 ps after the clock rose; the type's decision time 643.8 ps; 1069.6 fJ drawn over 419 rows
```

The two times differ by where each starts and ends; the type's figure is what
the check judged.

### Figures without plots

<!-- example: survey.look -->

```python
look(
    queries = {
        "late_clkb": query(
            test = "late_clkb",
            doc = """
                Each call's figures of the decisions with clkb late, at every condition, and no
                plot's table.
            """,
        ),
        "slow_or_hot": query(
            test = "decisions",
            where = corners("ss") + temperatures(125),
            measure = "cycles",
            doc = """
                Each call's figures of the decisions at ss, at any temperature, and at 125 degC, at
                any corner.
            """,
        ),
    },
)
```

`late_clkb` has no `where`, so it has each of its test's 20 calls,
`late_clkb/0/cycles/0` to `late_clkb/19/cycles/0`. `slow_or_hot` has 12: the ten
at 125 °C, of every corner and both common modes, and the two more at ss and −40
°C. Neither states columns, so `plots.arrow` lists each call's transient with
its rows and no file, and `figures.arrow` holds every field of every call: a
table of figures across conditions that PyArrow groups and sorts.

### A Monte Carlo sample

<!-- example: sample.look -->

```python
look(
    queries = {
        "sample_17": query(
            test = "offset",
            columns = [v(net("inp")), v(net("inn")), v(net("outp")), v(net("outn"))],
            seeds = [17],
            doc = "The cycles that gave Monte Carlo sample 17 its offset.",
        ),
    },
)
```

The offset test has no conditions, so the query has no `where`. Of its 30
samples it keeps seed 17: one call, `offset/0/offsets/16`, whose `seed` is 17,
its `offset` in `figures.arrow`, and its transient of 60 cycles, 300 ns and
25,076 rows, in `plots/0.arrow`.

### One scan of a search

<!-- example: fine_scan.look -->

```python
look(
    queries = {
        "fine_scan": query(
            test = "systematic_offset",
            where = corners("ss") * temperatures(125) * sweep("common_mode", q("0.8 1")),
            columns = [v(net("clk")), v(net("inp")), v(net("inn")), v(net("outp")), v(net("outn"))],
            named = ["fine scan"],
            doc = """
                The fine scan of the decision threshold's search at ss, 125 degC and a common mode
                of 0.8 of the supply: the cycles about the coarse scan's bracket.
            """,
        ),
    },
)
```

The `systematic_offset` test measures `threshold`, a `decision_threshold`, whose
search scans the input's difference in three stages: a coarse scan, then a fine
scan about its bracket, then a scan about each end of the fine scan's. The query
has one call, `systematic_offset/17/bracket/0`, with its figures, `lower`,
`upper` and `half_width` among them, and of its four scans the fine scan alone:
one row of `plots.arrow`, of stage 1 and simulation 0, its `name` `"fine scan"`,
and its transient, 310 ns and 25,912 rows, in `plots/0.arrow`. `<name>_check`
plans the first stage, the coarse scan, and leaves the name to the tables, as a
search's later stages have it.

## Not available yet

A look doesn't do these yet:

- **A device's static channel current**, `sign(vd − vs)·|id|`, without its
  capacitive currents. `i(term("DUT/M1.d"))` is the whole current into the
  drain.
- **A device's terminal current in a test's query**, which no check meters.
  Query the test's measure with `simulate`.

## Things to know

- **A look reads what a pool saved and no more**: the fixture's nets and sources
  and the type's probes, of a query that simulates the nets inside the block
  that its columns read too, which it saves, and the terminals' currents, which
  it meters, of an activity what sign-off's metered testbench saved, and of the
  bias point what the capture kept.
- **A look plans no analysis of its own**: the measurement type plans each
  analysis, its stimulus, stop and step, from its instance's parameters. A query
  of the look's own can give or alter those parameters, with `altered(...)` or
  an instance written whole, and no look can write an analysis that its type
  doesn't plan. A deck run by hand can
  ([simulations.md](simulations.md#running-a-sessions-deck-by-hand)), as a means
  of finding a cause and no evidence for a spec.
- **A look of the extracted netlist builds the block's layout, LVS and
  extraction** where they aren't built, as its pool does.
- **A one-off question costs a file, a target and a build.** Keep it in a
  scratch package.
- **A look isn't in a spec's file**: a look is writable where a spec isn't, in a
  scratch package, in another module, or of a sweep's variant.
