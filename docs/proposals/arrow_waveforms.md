<!--
SPDX-FileCopyrightText: Lumiary AB
SPDX-License-Identifier: Apache-2.0
-->

# Proposal: waveforms in Arrow files, from the solver to the checks

Status: proposed on 2026-12-02, from a downstream project's bug report: the
readings action of one bit slice of a SAR ADC's logic took 52 GB and ran a 48 GB
machine out of memory twice. Nothing is built and nothing was prototyped. The
code was read at main `2be2942d7` and, in review, at `0ba872e07`. Each figure
says what it is:

- *reported*: that project's own run, at its pinned Ledare `80355afd2`. Its
  readings action is main's. Its transients stored from time 0, as main's no
  longer do where the deck compiler can store the measured period alone, from
  two of its greatest steps before the period
  ([the decision](../internal/decisions/netlists_and_simulation.md)).
- *measured*: measured on that project's machine on 2026-12-02, at the same pin.
- *documented*: from Bazel's or arrow-rs's documentation or source, not tried.
- *calculated*: arithmetic from the figures that [Why](#why) states, in
  gigabytes of 10^9 bytes.

A separate change, in review on 2026-12-03, makes the readings action write its
readings through spool files so that its memory no longer grows with the pool's
activities. It keeps every file format. This proposal is about the formats, and
about what a pool plans. The lead decided its seven decisions on 2026-12-02 and
2026-12-03 ([Decisions for the lead](#decisions-for-the-lead)), and Sol reviewed
it on 2026-12-03, after which the pool's entries, the results' layout and what a
reading names were restated.

## What

Waveforms leave protobuf. A simulated plot becomes an
[Arrow IPC file](https://arrow.apache.org/docs/format/Columnar.html#ipc-file-format):
one column for each vector, float64, uncompressed, written a range of points at
a time and read through a memory map. A check's readings of an activity's period
name the plot's rows and hold no waveform. Protobuf keeps everything else.

- **Pools.** A pool plans, simulates and writes one entry for the conditions
  that differ only in their passive corner, where its bench places no PDK
  passive. Its readings still hold a reading for every condition; those of a
  group name the one that holds the values. This needs no new format, only a
  field more in the readings' protobuf.
- **Readings.** A check's `*_readings.binpb` keeps what the spec declares, the
  use, the block under test, the DC states' values and the errors. An activity's
  reading names rows of its result's plot, which the check's report maps.
- **Results.** A solver action's result becomes a small protobuf, with the
  request's digest and the text outputs, and an Arrow file for each plot. The
  kernel writes a plot a range of points at a time and never holds a whole one.
  How the files sit on disk under the pinned Bazel is [step 0](#steps)'s to
  establish.

## Why

The figures of the slice, from which the rest is calculated:

|  |  |
| -- | -- |
| Conditions of its use | 75: 5 corners, 5 passive corners, 3 supplies (*measured*) |
| Results of each of its two pools | 15 (*measured*) |
| One result of the electromigration check's pool | 810 vectors at 276,600 times, 1.79 GB (*reported*) |
| MOSFETs | 94 (*reported*) |
| The activity's period | 8 of the transient's 18 clock periods (*reported*) |

- **The readings hold the same waveform many times.** A testbench without a PDK
  passive compiles to the same deck at every passive corner, so the slice's pool
  has 75 entries and 15 results. The readings action reads each result five
  times and writes each period five times. Each period's currents then go to
  three checks' files, and so do its voltages. So a simulated period's currents,
  and its voltages, are on disk fifteen times, and its channels five times.
- **The memory followed from that.** The readings action kept every entry's
  encoded reading until it had read every pool. If the solver's steps were even,
  a period is 276,600 × 8/18, about 122,900 times. An entry's readings are a
  time and four values a MOSFET for its currents, the same for its voltages, and
  a time and three values a MOSFET for its channels: 377, 377 and 283 series.
  Over 75 entries that is 76.5 GB (*calculated*). The process was killed at 52
  GB (*reported*), before it had read both pools. A smaller pool of the same
  shape, 75 entries of 10 devices and about 552 times a period, has 41, 41 and
  31 series, which gives 37.4 MB by the same sum (*calculated*), and its files'
  distinct sequences are 37.6 MB (*measured*).
- **The disk would have followed.** Three files hold the currents, three the
  voltages and one the channels: 187.7 GB of readings (*calculated*), from 26.9
  GB of results in the electromigration check's pool (15 of 1.79 GB,
  *calculated*). The hot carrier check's pool saves other vectors, and its
  results' size at that step was not measured.
- **Every reader of a result decodes all of it.** A result is a protobuf whose
  fields are ngspice's raw plots. A reader reads the file, decodes it, which
  copies each plot, and, where it reads values, parses the plot, which copies it
  again. The same kill report had a measurement runner at 4.8 GB and each of two
  ngspice processes at 10.5 GB (*reported*). ngspice's plot holds every vector's
  value at one time together, so reading one vector touches the whole plot.
- **The kernel holds each plot twice.** It reads ngspice's file whole and copies
  it without two header lines (`normalize_raw`); then it holds every normalized
  plot while it encodes the result into one buffer (`ledare/sim/solver`).
- **The parent block can't be checked.** Twelve slices and the control logic
  would have needed several hundred gigabytes at the same rate (*reported*).

## Scope

In: which conditions a sign-off pool stores an entry for; the solver kernel's
output and its readers; the readings of the checks that read the
electromigration check's pool, and the check reports that read them.

Out: what ngspice itself holds while it simulates; the memory that Bazel is told
an action takes; which vectors a deck saves and over what span; the symmetry
calibration's readings, which are reduced before they are written; every other
protobuf of Ledare.

## Where the code stands

### A result

`ledare/sim/session.proto`'s `SessionResult` is the request's digest and a list
of named byte strings: each plot as ngspice wrote it, with its date and command
removed, and each text output. A solver action writes one,
`results_<stage>/<digest>.binpb`, declared by `_solve` in
`ledare/spec/simulation.bzl` as one file for each request of a `map_directory`
template. The template's function sees each request's file name and nothing of
its content.

The kernel's closure is in every solver action's key
(`//ledare/sim:kernel_closure_test`): it links prost, sha2, rules_rust's
runfiles library and the code generated from session.proto. A change to any of
it reruns every simulation of every block.

A session that the merge tool made of several requests names each member's
outputs `m<position>_<name>`, and `member_result` in
`ledare/spec/runner/results.rs` copies a member's plots out of it. `Results`
finds a member's session through the merged plan.

A stage's results directory keeps the results of the requests of an earlier
build. `ledare/spec/stale_results` removes them, a workaround that
[a decision](../internal/decisions/netlists_and_simulation.md) records: it
removes files directly in the directory and leaves subdirectories.

### Its readers

| Reader | Where | What it does with a plot |
| -- | -- | -- |
| The runner's decoder | `ledare/spec/runner/results.rs`, `spec_decode` | decodes each analysis's plot for advances, extractions and `Show`; a name that a plot repeats is its last vector's |
| The spec views | `ledare/view/spec/curves.rs`, `figure_requests.rs`, `op.rs` | read the curves that a view shows; the operating point view reads a result directly, its noise totals and the mark of a capture that failed among them |
| Sign-off's planners and readings | `ledare/signoff/measure/extract.rs`, `prepared.rs` | read a session's analyses, held to its read-back first |
| The operating point reader | `ledare/sim/op_point.rs` | reads an operating point's values |
| Python that stays | `ledare/sim/kernel.py`, `ledare/spec/measurements/framework/sessions.py`, `decode.py` | pass a result's bytes between the kernel's binary and the Rust decoder, for bench tests, characterization scripts and conformance tests |
| Python that goes | `ledare/sim/session_cache.py`, `ledare/spec/stages.py` | the same, for the in-process sweep and its pools |

All of the Rust read plots with the crate `raw_plot`, which
[a decision](../internal/decisions/netlists_and_simulation.md) keeps out of the
kernel's package so that an edit of the reader reruns no simulation.

[The sweeps proposal](bazel_sweeps.md) deletes `stages.py`,
`ledare/signoff/local_pool.py` and what `stages.py` calls of `session_cache.py`
at its step 4b, and keeps `kernel.py`, `sessions.py` and `decode.py` (its "Where
the code stands", and its thread's account on 2026-12-03). Its step 2, sessions
keyed by content, rewrites `_solve`, `solved` and the pool rules, and reruns
every solver session once.

### The readings

`ledare/signoff/readings.proto`'s `PoolReadings` holds, for each entry of the
pool, a `Reading`: a DC state's values (`Held`), or an activity's period
(`Cycled`: the times, and each terminal's value at each time, as packed
doubles). `ledare/signoff/measure/pool_readings.rs` writes nine files, one for
each check of `READERS`. Three hold the activities' currents, three their
voltages, and the hot carrier check's holds its channels, in a
`HotCarriersReadings` that has a decoder of its own
(`ledare/signoff/hot_carriers/channels.rs`).

What an activity's reading is computed from
(`ledare/signoff/measure/extract.rs`):

- **Currents and voltages** are vectors of the plot as they are: each terminal's
  metering source's current, and its net's voltage.
- **A channel's current is derived:** the device's static drain current, a
  magnitude, signed at each time by its drain's voltage less its source's.
- **A period** (`period`) checks that its stop is within the transient, and
  keeps the value interpolated at its start and every time after its start, to
  the transient's end.

Bazel keys each check's report on its readings' bytes, so that an edit that
leaves a check's readings the same reruns nothing of that check
([the sign-off decisions](../internal/decisions/signoff.md)). The reports are
Rust programs that decode the whole file (`ledare/signoff/readings.rs`). Python
still reads and builds readings in process (`ledare/signoff/readings.py`,
`pool_readings.py`, the fixtures' generators), and the fixtures' recordings
(`recordings.py`, `record_readings.py`) hold readings in text.

### What the pool's entries are

`catalog` in `ledare/signoff/measure/em_plan.rs`, and the hot carrier check's in
`channels_plan.rs`, make one entry for each bench at each condition, named by
its position, `bench/<n>`. A use's conditions are listed with the passive corner
outside the supply (`ledare/signoff/measure/hooks.rs`), so the conditions that
differ only in their passive corner aren't next to each other. The pool's
identity is a hash of the files that it is planned of, and a plan is held to it
and to the set of its entries' names (`validate` in `prepared.rs`). The merge
tool keeps one request for each distinct digest, and may make one session of
several requests. Nothing in the plan or the readings says that two entries read
the same result.

What the readings action decides in the pool's order, as it reads
(`pool_readings.rs`): a sequence keeps the first reading that failed and no
other; the check that nothing is at one condition twice is made before a failed
reading is reported, and of the pool of channels as each entry comes; and the
checks that read the DC states alone take an activity's failure as theirs.

The deck compiler is why the slice's five passive corners give one deck. It
first finds the condition's own corner and passive corner in the PDK, and
refuses one that the PDK lacks. Then, for a package that places no PDK passive
(`pdk_passives`, which takes external SPICE as one that may),
`ledare/sim/compile/deck.rs` takes the typical passive corner's sections of the
models. It decides that of the package that it is given: an activity's metered
copy of the testbench; and, of a DC state, first the testbench and then a
package built of the block's devices at the voltages that the first stage found.

What else of a condition a deck leaves unread doesn't make two conditions alike
for a check. A bench whose sources are fixed gives one deck at two supplies, but
the voltage check holds each condition to its own supply, and the high-voltage
well check chooses conditions by their supply. And a period's start and stop are
the spec's hooks', which read the condition's supply and can give two periods of
one deck.

Sign-off reads a reading's condition in about ten files, a few lines in each: as
the key by which a report finds a condition's supply or its limits, and as the
words of a finding, "`<state>` at `<condition>`". That is a count from a search,
not a reading of each.

## The design

### A pool's entries

A pool keeps its entries, one for each bench at each condition of the use, in
today's order: its *logical* entries. What changes is that the logical entries
of a group share one *stored* entry, which alone is planned, simulated and
written. A group is the conditions that differ only in their passive corner,
where the passive corner changes nothing. Within a group the corner, the
temperature and the supply are the same; nothing else of a condition is grouped
by this step.

What makes the passive corner change nothing, each stated in the code and held
by a test:

- **The decks.** Every package that the entry's stages submit passes the
  compiler's own test of placing no PDK passive: an activity's metered
  testbench, with the hot carrier pool's saves; a DC state's testbench, and its
  second stage's package of the block's devices. Every condition of the group is
  still held to the PDK as the compiler holds it, so a passive corner that the
  PDK lacks is refused as today. Where step 1 can't show the test of both stages
  of a DC state's bench, DC states' entries stay as they are.
- **The hooks.** What a spec's hooks read of a condition has no passive corner
  (`ledare/spec/runner/scope.rs`), so a bench, its transient, its period's start
  and stop and its steered inputs are the same across a group.
- **The checks.** None of the nine checks that read the pool has a limit, a
  supply or a choice of conditions that depends on the passive corner: the
  current limits are chosen by the temperature, the voltage check's by the
  supply, the well check's conditions by the supply's scale.
- **The reading.** The devices' placement in the bench and what a session is to
  read back of its stress are the same across a group.

How the two kinds of entry are kept apart:

- **The planners plan the stored entries.** A group's stored entry is that of
  its first condition in the use's order. Stored entries are named by their
  position among the stored ones.
- **The plan is bound to the catalog that made it.** The pool's identity gains
  the grouping's version and covers the ordered logical catalog and what the
  groups are made of, the fixtures' `--max-conditions` among it, which counts
  the use's conditions before they are grouped. A plan of entries made the old
  way, or of another catalog, is refused and not bound.
- **The readings action walks the logical entries, in today's order.** It reads
  a stored entry's result where the walk first reaches one of its logical
  entries, which is the stored entry's own, and gives the group's later ones the
  same reading. What it decides in the pool's order it decides of the logical
  entries: which reading failed first, that nothing is at one condition twice,
  in both pools, and an activity's failure that the checks of the DC states
  alone take. Where a failure's words name an entry, they name the logical one,
  as today.
- **A check's file holds the readings that it holds today, in today's order.**
  Step 1 adds one field to the existing `Reading`: `same_as`, in place of its
  values, the position of an earlier `Reading` of the same repeated field of the
  file as it is written, which holds them. The `Reading` keeps its own state and
  condition. The reference is always backward, as a group's first logical entry
  is its stored entry's own. Which readings a file holds doesn't change: the
  checks that read the DC states alone hold no activity's, though the walk
  counts the activities for them; the voltages hold the DC states' before the
  activities'; a sequence that fails holds none, and its error or failure as
  today; and the channels are a field and a failure of their own, in the hot
  carrier check's file, with their own catalog's groups. A check's readings
  still hold every condition of the use (`Use.conditions`), to which each check
  holds its own (`held_conditions`).
- **A report sees what it sees today.** The readings' decoders
  (`ledare/signoff/readings.rs`, the channels' in `hot_carriers/channels.rs`,
  and the Python's while it stays) give a report every logical entry, those of a
  group sharing the stored one's values. No report's code changes, so its order,
  its ties, its counts and which error it reports first are today's, the hot
  carrier check's frontier and the condition that it names among them, and its
  words and its tables are the same bytes. A report still computes at every
  condition; computing once for a group is a later change, a check at a time.
- **A parent's children and the recordings** keep what they hold: which child a
  finding is in; and a recording is compared with the readings as the decoders
  give them, every logical entry, exactly on x86 and within its tolerance
  elsewhere, as today.
- **No simulation reruns.** The requests that the merge tool writes, of every
  stage and with either models, the requests of sessions of several among them,
  are the same bytes at the same paths as before. With the solver's wiring, the
  kernel, the models and the execution's configuration unchanged, as step 1
  leaves them, that is every solver action's key. Step 1's gate holds it on
  every pool of the repository, and that a rebuild after it runs no
  `LedareSimulate` action. Every pool is planned again.

For the slice: 15 stored entries in each pool, of 75 logical ones. In today's
formats that alone makes its readings a fifth, 37.5 GB where they would have
been 187.7 GB (*calculated*), and the readings action reads each result once.

### The file

An Arrow IPC file, as arrow-rs's `arrow-ipc` writes it, with these limits, so
that the part of Arrow that Ledare depends on is small:

- Every column is float64 and holds no nulls.
- No compression and no dictionaries.
- Buffers are aligned to 64 bytes, stated in the writer's options and not left
  to the library's default, and the reader requires the alignment.
- **A plot's vectors are its columns, each of them, in its order.** A field's
  metadata holds the vector's name and its kind as ngspice wrote them, and, of a
  complex plot, which part it is. A reader finds a vector by that metadata, by
  its position, or by its name: the first of that name or the last, as each
  reader does today. The schema's metadata holds the plot's name and the
  format's version.
- A complex plot (an AC analysis) has two columns for each vector, its real and
  its imaginary parts. [Decision 3](#decisions-for-the-lead).
- A record batch is a range of consecutive points. Every batch but the last has
  the same number of rows, chosen so that a batch is a fixed number of bytes
  whatever the number of columns. Step 0 measures what that number should be.

One crate, `waveforms` in `ledare/sim`, holds the writer and the reader, apart,
and no other code names an Arrow type. The writer takes rows and writes batches.
The reader maps the file and gives a column as its batches' slices, or copied
into one vector where a caller wants that. A single vector copied is small; the
cost today is every vector at once.

arrow-rs's decoded arrays borrow a mapped file's bytes, through its
`FileDecoder` with `memmap2` and `bytes` (*documented*: the `zero_copy_ipc`
example, at arrow-ipc 60.2.0). The decoder copies a buffer that isn't aligned
unless it is told to require alignment, and the writer keeps a record of each
batch for the footer (*documented*). `arrow-ipc` depends on `arrow-array`,
`arrow-buffer`, `arrow-data`, `arrow-schema`, `arrow-select` and `flatbuffers`,
and has no default features (*documented*).

### Results

A solver action writes, for its session, a small protobuf, the request's digest
and the text outputs as `SessionResult` holds them today, and an Arrow file for
each plot.

**How they sit on disk is not settled.** Bazel's documentation has a
`template_ctx.declare_subdirectory`, with which a session's files would be a
directory of its own. The pinned Bazel, 9.3.3, has `declare_file` alone
(*documented*: its source). Step 0 establishes which of these serves, in this
order:

1. **Each plot a file that the template declares,** beside the session's
   protobuf. The template must then be given the plots' names, of which it sees
   only the request's file name today. The sweeps proposal's step 2 rewrites
   this wiring, and step 3 lands on it.
2. **One file for a session,** which holds its plots' Arrow files one after
   another, each aligned, and an index. A standard tool then opens a plot by its
   offset and not by its name.
3. **A newer Bazel,** as a dependency of step 3.

Whichever it is, `ledare/spec/stale_results` is taught it in the same change, so
that results of an earlier build still go.

The kernel reads ngspice's plot as it does now, checks its header as
`normalize_raw` does, and then reads its points a batch at a time, turns each
batch from points to columns, and writes it. It holds two batches and the
footer's record of each batch, not two plots. The file has neither ngspice's
date nor its command, so nothing is left to normalize.

- **A member of a merged session is the plots named `m<position>_...`,** and the
  session's shared outputs. `member_result` names them and copies nothing.
- **`Results` gives a reader a session's files,** and a reader opens the plot
  that it reads. Its cache of decoded results goes: a mapped file read twice is
  read from the page cache.
- **Every reader reads what it read.** The vectors' order and their kinds are
  today's. A name that a plot repeats is its last vector's to the runner's
  decoder and to sign-off, and its first's to `raw_plot`'s `real`, by which the
  operating point reader finds a noise total and the curves their x axis; the
  curves take the other vectors by their position. Each keeps its own, and a
  test holds both. The operating point view's direct reading and its mark of a
  failed capture are among the readers that change.
- **The Python that stays carries a result's place, not its bytes.**
  `kernel.py`'s `execute` removes its session's directory as it returns today.
  It comes to write a result where its caller says, which the caller keeps until
  it has decoded it. `sessions.py` and `decode.py` are ported to that.
  `stages.py` and `session_cache.py` get the least that keeps them working until
  the sweeps proposal deletes them.
- **The kernel gains a writer and no reader.** The decision that keeps plot
  reading out of the kernel's package holds: `waveforms`' reader is a crate
  apart from its writer, so that an edit of the reader reruns no simulation. The
  kernel's closure gains the Arrow crates above.
- **`raw_plot` stays for the tests.** `raw_testing.py` reads ngspice's own
  plots, and the tests hold the Arrow files to it value for value, bit for bit.

### Readings

A check's readings file stays a `PoolReadings`. An activity's reading names its
result's own rows and holds no waveform: `Reading.measured` gains a case beside
`Held` and `Cycled`, `Stored`, which holds

- **the plot,** as the readings action found it after it bound the entry and
  held its session to its read-back: which of the pool's results directories,
  the session's file, which is a session of several's where the merge made one,
  and the plot in it;
- **the rows.** The time is the column that `Analysis::x` gives today: the
  plot's first vector's name, and of the vectors of that name the last. A period
  is the value at its start and every row whose time is after its start, once
  its stop is found within the transient by today's tolerance. Where those rows
  are exactly the rows from one row to the plot's end, `Stored` holds that row;
  they may be none, as where the start is at the last time;
- **each series,** in today's order of devices and terminals, as a recipe over
  the plot's columns: a current or a voltage is a column; a channel's current is
  its drain current's column, a magnitude, signed at each row by its drain's
  column less its source's;
- **the first point:** the period's start, and each series' value there, as
  `period` computes it today: interpolated of the series as the recipe gives it,
  over the plot's whole time column, whatever its order. A `Stored` and a
  `Cycled` take it by the same calculation.

Where the rows after the start aren't such a range, as where a time decreases or
isn't a number, the reading is today's: the readings action writes the period as
a `Cycled`, chosen row by row as `period` chooses. So nothing that reads today
is refused. What this section says of memory is of a `Stored`; a `Cycled` is
read and held as today.

A report's reading goes through the paths that it uses today, which give it a
series of a `Stored` or of a `Cycled` alike: the devices' currents and voltages
of `ledare/signoff/readings.rs`, and the channels of `hot_carriers/channels.rs`.
`Cycled` stays too for the fixtures' recordings, which hold a period in the
recording itself, so that a fixture's inputs are the same bytes on every CPU.
The recorder writes a `Cycled` of what a `Stored` names, and it and the test
that holds the recordings are given the results that the readings name.

- **The readings action copies no waveform of a `Stored`.** Its spool stays, for
  the periods that it still writes whole. It still finds what reading a period
  finds today, a vector that the plot lacks or a period outside its transient,
  from the plot's columns and its times, and records it as today, for the checks
  that read the DC states alone too.
- **A report opens only the plots that its readings name,** so it reads no
  result that wasn't held to its read-back.
- **A report's action takes whole directories of results.** Bazel gives an
  action its inputs before any readings exist, so a report can't be given the
  plots that its readings will name. It takes the results directories of the
  stages that its readings can name: the electromigration, the resistor, the
  voltage, the diode bias and the high-voltage well checks the electromigration
  check's pool's; the hot carrier check its own pool's; the poly checks, which
  read the DC states alone, none. Its key then holds every session, plot and
  text output in them, and it reruns when any of them changes, whether or not
  its readings name it.
- **A report borrows a `Stored`'s series from the map.** It reads a series a
  batch at a time, and allocates one only where it computes one, as a channel's
  current. Two checks hold more today, and changing how they fetch a series
  isn't enough for them. The electromigration check fetches every device's
  waveforms of every period and keeps arrays that it derives of each. The hot
  carrier check holds every period's times, current and voltages of a device
  before it finds its frontier. Both come to borrow, and to keep of a period
  what they reduce it to, so that what they allocate of waveforms doesn't grow
  with the periods. The points that qualify for the hot carrier check's
  frontier, which it gathers and sorts, stay the check's own.
- **Where a reading fails,** the readings record the error as today and name no
  plot.

For the slice at the step it was simulated at, the readings hold no waveform,
where the nine readings files would have been 187.7 GB (*calculated*). How large
the waveforms on disk then are is the two pools' results, of which the hot
carrier check's were not measured.

## Steps

Each step lands by itself, but step 3 where it shares a rerun with the sweeps
proposal's step 2, leaves every test passing, and revises the decisions that it
changes ([below](#what-it-changes-of-the-decisions)). What Sol's reviews left to
a step, the step's brief carries
([What the steps' briefs carry](#what-the-steps-briefs-carry)).

0. **Prototype, in `scratch/`.** The Arrow crates in the crate universe. A
   writer and a mapped reader of a synthetic plot of 810 columns and 276,600
   rows. Measured: the writer's and the reader's peak memory and time; the
   file's size against the raw plot's; that two runs write the same bytes; that
   a column read touches only its own pages. Which of
   [the results' layouts](#results) the pinned Bazel builds, with a consumer
   that reads it. The list of what the kernel's closure would gain. This step
   decides whether arrow-rs serves, or which format of
   [Decision 1](#decisions-for-the-lead)'s order does, the batch size, and the
   layout.
1. **A pool's entries.** In today's formats, the readings' protobuf with a field
   more, and with nothing of Arrow, so it can land while step 0 runs. Plans
   every pool again and reruns every pool's readings and reports; reruns no
   simulation. The Python that reads and builds readings in process, and the
   fixtures' generators and recordings, are carried with it while they stay.
2. **The `waveforms` crate:** writer, reader, the limits above checked on
   reading, tests against `raw_testing.py`'s oracle, and a test that holds the
   bytes of a small file, so that an upgrade that moves them is seen. Nothing
   uses it yet.
3. **Results.** The kernel writes a session's protobuf and plots; every reader
   of [Its readers](#its-readers) reads them, in the same change, the readings
   action among them, which still writes each period into its readings. It
   reruns every simulation of every block. It is written on the sweeps
   proposal's step 2, which rewrites the same solver wiring and reruns every
   simulation too. Tested and merged together, the two share one rerun; merged
   after it, step 3 takes one of its own, which
   [Decision 6](#decisions-for-the-lead) allows.
4. **Readings name a result's rows.** `Stored`; the reports take the results and
   read through the map. Reruns every pool's readings and the reports of the
   checks that read activities; reruns no simulation.

## What the steps' briefs carry

From Sol's third review, for the implementing steps and their own reviews:

- **Step 1.** Stored entries have dense names for the plan's lookup, and a
  failure keeps the logical `bench/<n>`: `data_of` passes the invocation's name
  into the read-back's error today, so a test fails a stored entry whose name
  differs from its logical one. The stored entries' coverage is held at each
  stage's bind and at the last, and a test binds another logical catalog of the
  same stored names. The merge orders a session's members by their digests, so
  the invocations' names needn't move the solver's requests.
- **Step 1.** `same_as` is resolved in both of the Rust decoder's paths, the
  readings' metadata and the fetch of a device's waveforms, in the channels'
  decoder and in the Python's. The fixtures' generators may keep writing
  readings whole. Fresh readings are resolved before they are recorded and
  compared, the compressed fixture goldens and the framework tests' SHA-256
  baselines among them, so that today's expected values test the resolved
  readings.
- **Step 3.** The operating point reader's values, as its noise totals, are the
  first vector's of a name. The Python that calls the kernel directly
  (`ledare/spec/measurements/testing/testing.py` among it) and what stays of the
  session cache are ported with `kernel.py`.
- **Step 1.** `same_as` is tested against the positions of each field as it is
  written, the voltages' among them, where the DC states' readings come before
  the activities'.
- **Step 4.** `local_pool.readings_of` returns readings after it removes the
  directory that they would name: step 4 follows the local pool's removal, or
  keeps its results until the readings are read. The hot carrier check's file
  stays a `HotCarriersReadings` around its pool's readings.

## Acceptance

- **Step 1.** Every check's readings as the decoders give them, every report and
  every sign-off table are the same bytes as before, on every block of this
  repository, and so are the words of a pool that fails to bind or to read, on
  the fixtures that fail. Every pool's merged requests, of every stage and with
  either models, are the same bytes at the same paths, and a rebuild runs no
  `LedareSimulate` action. A fixture pool of a bench without a PDK passive, at a
  use with several passive corners, stores one entry for them; a bench with one,
  and conditions that differ in their supply, store an entry each; and a plan of
  another catalog is refused.
- **Step 3.** Every measurement's value, every reading and every report is the
  same bytes as before. The Arrow files hold ngspice's values bit for bit, for
  Op, Dc, Ac, Tran and Noise, signed zeros, infinities and NaNs among them, with
  a plot that repeats a name, the vectors' kinds and order, the operating point
  view's noise totals and a capture that failed. The kernel's peak memory on a
  plot of the prototype's size is within a stated bound of its memory on a small
  one, measured and recorded.
- **Step 4.** Every check's report and sign-off table is the same bytes as
  before, the electromigration and the hot carrier checks' orders and ties among
  them. A pool's readings hold no waveform but a `Cycled`'s, of a plot whose
  rows after a start aren't a range. Of `Stored` readings, the readings action
  allocates no waveform, and what a report allocates of waveforms doesn't grow
  with the periods that it reads, measured by what each allocates, as resident
  memory counts the pages that it maps, and recorded beside the rules' declared
  memory.
- **Steps 2 to 4.** `kernel_closure_test` lists what entered, and the
  pinned-bytes test of step 2 passes.

## What it changes of the decisions

- [Protobuf for Ledare's own data formats](../internal/decisions.md): a series
  of numbers that a program reads a part of is an Arrow file, named `.arrow`,
  which a protobuf names; why, and that nothing else is.
- In
  [netlists and simulation](../internal/decisions/netlists_and_simulation.md):
  "ngspice's raw plots are read ... never by the solver's kernel" (the kernel
  writes plots as Arrow files; the reader stays out of its package; `raw_plot`
  reads ngspice's own files for the tests); "A solver action runs the kernel
  alone, ..." (what the kernel links and writes); "Stale results are removed
  ..." (the results' layout).
- In [sign-off](../internal/decisions/signoff.md): the readings' decisions (a
  pool stores one entry for the conditions that differ only in a passive corner
  that changes nothing; a check's key is its readings file and, from step 4, the
  results directories that its readings can name); the pool of channels' account
  of its entries.
- `session.proto`'s and `kernel_closure_test`'s accounts of what the kernel
  holds.

## Risks

- **An Arrow upgrade reruns every simulation,** as a prost upgrade does today.
  The crates are pinned, so it happens when someone chooses to upgrade. The
  pinned-bytes test shows it before it merges.
- **arrow-rs's mapped reading is its lower-level interface.** If it copies, or
  validates by reading every value, the reader gains nothing. Step 0 measures
  it. The fallback is the next of [Decision 1](#decisions-for-the-lead)'s order.
- **The results' layout depends on what the pinned Bazel declares,** and on the
  sweeps proposal's step 2, which rewrites the wiring that declares it. Step 3
  is written on that step, not beside it.
- **A group could hold conditions that a check tells apart.** Step 1 groups by
  the passive corner alone, and holds by tests that no hook, check or deck of a
  group reads it. A check that came to have a limit by passive corner would have
  to say so there.
- **A report's key grows at step 4,** from its readings' bytes to its pool's
  results. A report reruns where a result changes that its readings don't name.
- **A reader of many columns reads many batches.** A column is as many slices as
  the plot has batches. Readers that want one slice copy the column. Step 0
  measures what the batch size costs each way.
- **A mapped file that is cut short faults the process.** Bazel's outputs don't
  change once written; the reader checks the footer and the file's length before
  it reads a batch.

## Decisions for the lead

1. **Arrow, or a file of Ledare's own.** A file of Ledare's own (an index and
   raw little-endian float64 columns) is about a hundred lines, adds nothing to
   the kernel's closure, and its bytes can't move. Arrow adds a library to the
   closure and gives a format that pyarrow, polars and DuckDB open. *Decided on
   2026-12-02:* a format that other tools read, as an agent or a person may want
   to read these files one day. Arrow with arrow-rs, if step 0 shows that the
   mapped reader copies nothing and the closure is the six crates and what they
   need. If arrow-rs doesn't serve, another implementation of Arrow's file
   format, and then another standard format, as NumPy's `.npy` (a header and the
   raw values, one array to a file, which maps as well), before a file of
   Ledare's own.
2. **Readings before results, or results first.** *Decided on 2026-12-03* for
   readings first, and overtaken the same day by Decisions 4 and 7: the readings
   name the results' rows and write no file of their own, so the results come
   first.
3. **A complex value as two columns, or as one column of pairs.** Two columns
   keep every column float64. A column of pairs (a fixed-size list of two) keeps
   ngspice's layout and reads as a complex array. *Decided on 2026-12-03:* two
   columns, for the smaller subset of Arrow.
4. **Readings copy a period, or name the result's rows.** Naming them, the
   readings hold no waveform and the readings action copies nothing. It costs
   that every report takes its pool's results directories as inputs, and so
   reruns when any result in them changes, and that the readings' step waits for
   the results'. *Decided on 2026-12-03:* the readings name the result's rows,
   as step 4. The waveforms that the readings would copy are not a small part of
   the disk: Bazel's caches for Ledare work already take several hundred
   gigabytes on each of the lead's two machines (the lead's account), which many
   users won't have to spare.
5. **Entries that share a simulation: in the readings, or in the pool's plan.**
   In the readings, the reader binds every entry and finds by a key which share
   a period. In the plan, a pool stores one entry for a group of conditions.
   *Decided on 2026-12-03:* in the plan, as step 1
   ([A pool's entries](#a-pools-entries)), which needs a field more in the
   readings' protobuf, no new format and no simulation. After Sol's review the
   groups are those of the passive corner alone, and a report still sees an
   entry for every condition.
6. **Whether step 3 waits for another change that reruns every simulation.**
   *Decided on 2026-12-02:* a rerun for this alone is to be avoided where it can
   be; a target, not a requirement. *On 2026-12-03:* step 3 may take a rerun of
   its own. The sweeps proposal's step 2 reruns every solver session and
   rewrites the same wiring, so step 3 is written on it: merged with it, they
   share a rerun; merged after it, step 3 takes its own. Not proposed: an action
   after the kernel's that writes a result's Arrow files from its protobuf,
   which reruns no simulation and holds every result on disk twice.
7. **Whether the readings get waveform files of their own before the results are
   Arrow files.** The readings action would copy each period into three files
   that the pool's checks share, 15.3 GB for the slice (*calculated*), until
   step 4 removes them. *Decided on 2026-12-03:* not built. Nothing is built in
   this proposal to be removed in it unless the proposal's work needs it, and it
   doesn't: step 0 and step 2's tests prove the crate.

## Not chosen

- **One table for every result, a row for each vector** (the vector's name, its
  plot, and a list of its values). Every result would have one schema and one
  file. A batch could then not be a range of points, so the kernel could not
  write a plot a part at a time with the library's writer, and a table of lists
  is less direct to plot.
- **Parquet.** Its pages are encoded and compressed, so a reader decodes them
  into memory; it is for storage smaller than the data, not for mapping.
- **Compression.** A compressed buffer is decoded into memory, and simulated
  waveforms of doubles compress little.
- **Keeping protobuf and mapping it.** A reader can map a `SessionResult` and
  find a plot's bytes without decoding the message, and ngspice's plot can be
  read in place. That fixes the readers' copies and neither the plot's layout by
  points nor the kernel's memory, and the readings would still repeat.
- **Reading each result once inside the readings action, with the formats
  kept,** and **entries that share a period found by a key in the readings
  action**: the sessions' digests, the period's start and stop, the devices'
  placement. Both leave the pool planning and binding every entry, and the key
  has to hold everything that a reading is computed from. Step 1 removes the
  need where it groups. Entries that share a result for another reason, as a
  bench with fixed sources at two supplies, still each read it.
- **Groups by what a deck reads of a condition.** Two conditions of one deck can
  differ for a check: by their supply, or by the period that the hooks give.

## Left for later

- **ngspice's own memory.** It held 10.5 GB for a 1.79 GB plot (*reported*).
  Whether it can write a plot as it simulates, within a session that a script
  drives, is not looked into.
- **The memory that Bazel is told.** The solver and the readings actions state
  512 MB whatever they read. Once both are bounded by a batch and not by a plot,
  the stated figure can be a measured one.
- **Wider groups.** Conditions that differ in more than a passive corner, where
  the hooks' output, the period, the placement, the read-back and every check's
  limits are shown to be the same.
- **A report that computes once for a group,** a check at a time.
- **Other pools.** Whether the spec's pools and the symmetry calibration plan
  conditions that their decks can't tell apart is not looked into.
